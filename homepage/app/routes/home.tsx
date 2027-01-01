import type { ArdoMetaFunction } from "ardo/runtime";
import {
  MonoActions,
  MonoAside,
  MonoAsides,
  MonoCapabilityGrid,
  MonoChapter,
  MonoEcosystemFinale,
  MonoHeroInstall,
  MonoInterlude,
  type MonoLayerItem,
  MonoLayerStack,
  MonoPhotoSheet,
  MonoProductPage,
  MonoSpread,
} from "ferramenta-family/monografie";
import { banner, crop, loupe, opening } from "ferramenta-family/photography/ferrisma";
import diagnostics from "../diagnostics.json";
import {
  blob,
  mib,
  NAME,
  OUTCOMES,
  path,
  PORTS,
  PRODUCT,
  RELEASE,
  REPOSITORY,
  SPEED_SUMMARY,
} from "../ferrisma";
import { Race } from "../home/Race";
import { RecipeStage } from "../home/RecipeStage";
import { Workbench } from "../home/Workbench";
import runs from "../recipe-runs.json";

export const handle = { layout: "bare" };
export const meta: ArdoMetaFunction = () => [
  { title: "Ferrisma — The all-Rust image pipeline, down to the codecs" },
  {
    name: "description",
    content:
      "Decode a photo once and write every crop, width and format from its original pixels, in linear light. Rust ports of libjpeg-turbo, libwebp, libjxl and libavif, plus a native PNG codec and JPEG encoder, with a report for every conversion.",
  },
];

/* The first saved run: every figure about the recipe on this page comes from it. */
const [run] = runs;
if (run === undefined || run.requests !== 1) {
  throw new Error("The page expects the first recipe run to need one decoder request");
}

const FEATURES = "jpeg-read,webp-write,avif-write,icc";
const COMMANDS = {
  rust: `cargo add ferrisma --features ${FEATURES}`,
  cli: "cargo install --locked --features cli ferrisma",
};

const CAPABILITIES = [
  {
    tag: "Recipes",
    title: "Name every file up front",
    summary: "Crops, widths and formats go into one recipe. The photo is decoded once for all.",
    meta: "See the recipe",
    href: "#use",
  },
  {
    tag: "Linear light",
    title: "Keep fine detail bright",
    summary: "Pixels are averaged by the light they send out, in 32-bit float.",
    meta: "See the test chart",
    href: "#linear-light",
  },
  {
    tag: "Focus",
    title: "Keep the subject in frame",
    summary: "Set a point or a box, and each new shape is cut around it.",
    meta: "Move the crop",
    href: "#focus",
  },
  {
    tag: "Quality",
    title: "Set quality once",
    summary: "Low, Medium, High and Lossless align WebP, AVIF, JPEG XL and JPEG on one scale.",
    meta: "Compare the formats",
    href: "#quality",
  },
  {
    tag: "Color",
    title: "Know why a file was refused",
    summary: "Missing color, HDR and CMYK stop with a reason your code can match on.",
    meta: "Read the diagnostics",
    href: "#color",
  },
  {
    tag: "Ports",
    title: "Build with Cargo alone",
    summary: "No C compiler, CMake or NASM. The codecs are Rust and checked against C.",
    meta: "Follow the checks",
    href: "#rust",
  },
];

const LAYERS: MonoLayerItem[] = [
  {
    code: "L1",
    role: "Codecs",
    title: "Four Rust codec ports, plus our own PNG codec and JPEG encoder",
    metric: `${PORTS.length} ports`,
    status: "Pinned originals",
    chips: ["libjpeg-turbo", "libwebp", "libjxl", "libavif + libaom + dav1d", "PNG codec", "JPEG encoder"],
    tone: "core",
  },
  {
    code: "L2",
    role: "Contract",
    title: "Color and orientation settled first",
    metric: "Strict",
    status: "Default policy",
    chips: ["ICC and CICP", "EXIF orientation", "Alpha", "HDR by choice"],
    tone: "standard",
  },
  {
    code: "L3",
    role: "Engine",
    title: "One decode, then each resize in linear light",
    metric: `${run.requests} decode`,
    status: `${run.files.length} files`,
    chips: [
      "Crops, focus & rotate",
      "Linear light & sharpen",
      "Flatten, extend & composite",
      "Shared resizes",
    ],
    tone: "optional",
  },
  {
    code: "L4",
    role: "Output",
    title: "Encoders with an account of every buffer",
    metric: "2 GiB",
    status: "Default budget",
    chips: ["WebP", "AVIF", "JPEG XL", "PNG", "JPEG"],
    tone: "ecosystem",
  },
];

const REPORT: [string, string][] = [
  ["decoder_requests", String(run.requests)],
  ["resize_executions", String(run.resizes)],
  ["shared_intermediate_reuses", String(run.reuses)],
  ["source_buffer_bytes", mib(run.sourceBufferBytes)],
  ["peak_managed_bytes", mib(run.peakManagedBytes)],
];

/** Every upstream project whose code the ports translate, with its own license. */
const ORIGINALS = [
  {
    name: "libjpeg-turbo",
    href: "https://github.com/libjpeg-turbo/libjpeg-turbo",
    license: "codecs/libjpeg-turbo-rs/LICENSE.md",
    terms: "IJG and zlib",
  },
  {
    name: "libwebp",
    href: "https://chromium.googlesource.com/webm/libwebp",
    license: "codecs/libwebp-rs/LICENSE",
    terms: "BSD",
  },
  {
    name: "libjxl",
    href: "https://github.com/libjxl/libjxl",
    license: "codecs/libjxl-rs/LICENSE",
    terms: "BSD",
  },
  {
    name: "libavif",
    href: "https://github.com/AOMediaCodec/libavif",
    license: "codecs/libavif-rs/LICENSE",
    terms: "BSD",
  },
  {
    name: "libaom",
    href: "https://aomedia.googlesource.com/aom",
    license: "codecs/libavif-rs/crates/aom/LICENSES/LICENSE",
    terms: "BSD",
  },
  {
    name: "dav1d",
    href: "https://code.videolan.org/videolan/dav1d",
    license: "codecs/libavif-rs/crates/dav1d/LICENSES/COPYING",
    terms: "BSD",
  },
];

function Provenance() {
  return (
    <div className="fx-provenance">
      <p>
        The codec ports are translations. Their design, and years of tuning, belong to the people
        who wrote the originals:
      </p>
      <ul>
        {ORIGINALS.map(({ name, href, license, terms }) => (
          <li key={name}>
            <a href={href}>{name}</a> · <a href={blob(license)}>{terms} license</a>
          </li>
        ))}
      </ul>
      <p>
        This software is based in part on the work of the Independent JPEG Group. The engine itself
        is licensed under MIT or Apache-2.0.
      </p>
    </div>
  );
}

function Report() {
  return (
    <MonoChapter
      id="report"
      label="Reports"
      title="Every conversion tells you what it did"
      lead={
        <p>
          Each part of the input has one of three outcomes. It is carried into the output, it is
          left out and named in the report, or the job is refused with a typed reason. The report
          also counts the decodes, the resizes and the buffers the engine held.
        </p>
      }
    >
      <MonoPhotoSheet
        photo={opening}
        label={`Report for ${run.files.length} files`}
        meta="RecipeReport"
      >
        <dl className="fx-report">
          {REPORT.map(([field, value]) => (
            <div key={field}>
              <dt>{field}</dt>
              <dd>{value}</dd>
            </div>
          ))}
        </dl>
      </MonoPhotoSheet>
      <MonoSpread layout="balanced">
        <div>
          <h3>Memory you can plan for</h3>
          <p>
            The engine’s own buffers count against a budget, 2 GiB unless you change it. Work inside
            the codecs is reported as an estimate, and the budget does not enforce it.
          </p>
          <a href={blob("docs/adr/0004-buffer-ownership-and-budget.md")}>
            How buffers are counted&nbsp;→
          </a>
        </div>
        <div>
          <h3>The same rules in every format</h3>
          <p>
            Transparency, gray, depth, orientation and color signals get the same treatment in each
            format that can carry them. The matrix lists the exceptions and why they exist.
          </p>
          <a href={path("guide/supported-matrix")}>Check the format matrix&nbsp;→</a>
        </div>
      </MonoSpread>
    </MonoChapter>
  );
}

const SIDE_CHECKS = "docs/benchmarks/v1.0-three-column-2026-12-30.md#correctness-side-checks";
const AOM_CHECKS =
  "codecs/libavif-rs/docs/adr/0058-dispatch-hand-translated-x86-simd-on-gnu-linux.md";

function Evidence({ record, port }: { record: string; port: string }) {
  return (
    <>
      <a href={blob(record)}>Test record&nbsp;→</a>
      <a href={path(port)}>About the port&nbsp;→</a>
    </>
  );
}

function Ports() {
  return (
    <MonoChapter
      id="rust"
      label="Codec ports"
      title="Each port has to match its original"
      lead={
        <>
          <p>
            We run the Rust ports and the C or C++ libraries they translate on the same inputs and
            compare the results. The engine crate forbids unsafe code. The ports still contain it,
            and the <a href={blob("docs/unsafe-review.md")}>unsafe review</a> says where.
          </p>
          <p>
            No port has passed the full 1.0 quality gate on both processor families yet. These are
            recorded results so far.
          </p>
        </>
      }
    >
      <MonoAsides>
        <MonoAside label="JPEG" links={<Evidence record={SIDE_CHECKS} port="codecs/jpeg" />}>
          <p>
            Four camera files decode to the same checksums as libjpeg-turbo 3.2.1 on five test
            platforms.
          </p>
        </MonoAside>
        <MonoAside label="WebP" links={<Evidence record={SIDE_CHECKS} port="codecs/webp" />}>
          <p>
            All 28 encode, decode and round-trip checks agree with libwebp 1.6.0 on five test
            platforms.
          </p>
        </MonoAside>
        <MonoAside
          label="JPEG XL"
          links={<Evidence record="codecs/libjxl-rs/docs/CONFORMANCE.md" port="codecs/jpeg-xl" />}
        >
          <p>
            The decoder passes 27 of 27 level 10 and 24 of 24 level 5 cases in the conformance
            suite.
          </p>
        </MonoAside>
        <MonoAside
          label="AVIF"
          links={
            <Evidence record="docs/benchmarks/v1.0-argon-dav1d-2026-11-23.md" port="codecs/avif" />
          }
        >
          <p>
            82 of 82 <a href={blob(AOM_CHECKS)}>libaom test cases</a> match with AVX2, SSE4.1 and
            scalar code. The dav1d port passes all 2,763 Argon streams.
          </p>
        </MonoAside>
      </MonoAsides>
      <MonoActions>
        <a href={path("how-it-is-built#gate")}>Where each port stands&nbsp;→</a>
        <a href={path("how-a-port-is-made")}>Follow a port from C to Rust&nbsp;→</a>
      </MonoActions>
    </MonoChapter>
  );
}

export default function Home() {
  return (
    <MonoProductPage
      guide={path("guide/getting-started")}
      hero={{
        product: PRODUCT,
        photo: opening,
        banner,
        instrumentLabel: opening.alt,
        title: NAME,
        subtitle: "The all-Rust image pipeline, down to the codecs",
        pitch: (
          <>
            <p>
              Decode a photo once, then write every crop, width and format from its original pixels.
              Early preview: the API can change before 1.0.
            </p>
            <MonoHeroInstall
              commands={[
                { id: "cli", label: "CLI", command: COMMANDS.cli },
                { id: "rust", label: "Rust", command: COMMANDS.rust },
              ]}
            />
          </>
        ),
        figures: [
          {
            value: run.files.length,
            label: "files from a single decode in the recipe below",
            href: "#use",
          },
          {
            value: SPEED_SUMMARY.cells,
            label: "published timings of the Rust ports against their C and C++ originals",
            href: "#speed",
          },
          {
            value: OUTCOMES.length,
            label: `outcomes for every part of the input: ${OUTCOMES.slice(0, -1).join(", ")} or ${OUTCOMES.at(-1)}`,
            href: "#report",
          },
          {
            value: PORTS.length,
            label: `codec ports in Rust: ${PORTS.map(({ format }) => format).join(", ")}`,
            href: "#rust",
          },
        ],
      }}
      install={{
        label: "Installation",
        title: "Try it on your own photos",
        lead: (
          <p>
            Use the crate to run recipes, or the command line to convert one file. Ferrisma{" "}
            {RELEASE} needs Rust 1.99 or later. AVIF runs on macOS ARM64, Linux x86-64 and ARM64,
            and Windows x86-64.
          </p>
        ),
        commands: [
          {
            value: "rust",
            label: "Rust",
            command: COMMANDS.rust,
            note: (
              <>
                These features run the recipe above. AVIF does not build with{" "}
                <code>panic = &quot;abort&quot;</code>; see the{" "}
                <a
                  href={`${blob("docs/publishing.md")}#3-consumer-profile-requirements-of-the-avif-packages-209`}
                >
                  build profile notes
                </a>
                .
              </>
            ),
          },
          {
            value: "cli",
            label: "CLI",
            command: COMMANDS.cli,
            note: "Includes every format. Run ferrisma --help for the options.",
          },
        ],
      }}
      links={
        <MonoActions>
          <a href={path("guide/getting-started")}>Read the guide&nbsp;→</a>
          <a href={path("guide/status")}>Current status&nbsp;→</a>
          <a href={REPOSITORY}>GitHub&nbsp;→</a>
        </MonoActions>
      }
      finale={
        <MonoEcosystemFinale
          product={PRODUCT}
          title="Built on the work of the codec authors"
          provenance={<Provenance />}
        />
      }
    >
      <MonoChapter
        id="use"
        label="Recipes"
        title="Six files, one decode"
        photo={{ ...crop, position: "right" }}
        lead={
          <>
            <p>
              A responsive page needs the same photo at several widths and in more than one format.
              Convert them one by one, and the photo is decoded again for every file.
            </p>
            <p>
              A Ferrisma recipe lists them all. The engine decodes once and resizes each width from
              the source pixels, never from a larger thumbnail. A new breakpoint is one more number.
            </p>
          </>
        }
      >
        <RecipeStage />
      </MonoChapter>
      <MonoChapter id="capabilities" label="Capabilities" title="One pipeline from upload to page">
        <MonoCapabilityGrid items={CAPABILITIES} />
      </MonoChapter>
      <MonoChapter
        id="speed"
        label="Speed"
        title="Ahead of Sharp and libvips on large photos"
        photo={{ ...loupe, position: "left" }}
        lead={
          <>
            <p>
              On four photos from 24 to 60 megapixels, Ferrisma finished 3.0 to 7.9 times sooner
              than Sharp at the same measured quality, with less memory and smaller files.
            </p>
            <p>
              The numbers are from Ferrisma 0.5.0 on one Mac that was also running other work, so
              treat them as indicative. Every tool resized in linear light. For cross-platform
              5-engine batch benchmarks (Sharp, <code>@napi-rs/image</code>, a Rust DIY stack, and
              ImageMagick 7), see <a href={path("compare")}>Compare engines</a>.
            </p>
          </>
        }
      >
        <Race />
      </MonoChapter>
      <MonoChapter
        id="architecture"
        label="Architecture"
        title="Rust from the file to the pixels and back"
        lead={
          <p>
            Each layer hands the next one a settled answer. By the time a pixel is resized, its
            color, orientation and transparency are known.
          </p>
        }
      >
        <MonoLayerStack
          label="Layers of the Ferrisma pipeline"
          layers={LAYERS}
          footerText="Cargo features decide which formats end up in your build."
          footerActions={<a href={path("how-it-is-built")}>How Ferrisma is built&nbsp;→</a>}
        />
      </MonoChapter>
      <MonoInterlude
        src={path("recipe/1440.webp")}
        small={path("recipe/960.webp")}
        alt="The test landscape: a hiker in red above a mountain lake at first light."
      />
      <MonoChapter
        id="workbench"
        label="Workbench"
        title="Judge the pixels yourself"
        tone="steel"
        lead={
          <p>
            These are saved results from Ferrisma {diagnostics.release}. Nothing is encoded in your
            browser.
          </p>
        }
      >
        <Workbench />
      </MonoChapter>
      <Report />
      <Ports />
    </MonoProductPage>
  );
}
