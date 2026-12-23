import type { ArdoMetaFunction } from "ardo/runtime";
import { ArdoCodeBlock } from "ardo/ui";
import {
  MonoAction,
  MonoActions,
  MonoChapter,
  MonoDisclosure,
  MonoInstall,
  MonoMagazine,
  MonoMagazineHero,
  MonoSpread,
  MonoExampleSwitch,
} from "ferramenta-family/monografie";
import { banner, opening, crop, loupe } from "ferramenta-family/photography/ferrisma";
import {
  OUTCOMES,
  PORTS,
  PRODUCT,
  QUALITY_LEVELS,
  REPOSITORY,
  RELEASE,
  path,
  blob,
} from "../ferrisma";
import { Recipe, Comparison } from "../Recipe";
import runs from "../recipe-runs.json";

export const handle = { layout: "bare" };
export const meta: ArdoMetaFunction = () => [
  { title: "Ferrisma — Responsive image processing for Rust" },
  {
    name: "description",
    content:
      "Generate multiple crops, widths and formats from one photo with a single Rust recipe. Inspect real WebP and AVIF files, compare quality and explore the codec ports.",
  },
];

/* The first saved run of the recipe chapter: the files it wrote from one decode. */
const [recipeRun] = runs;
if (recipeRun === undefined || recipeRun.requests !== 1) {
  throw new Error("The opening figure expects the first recipe run to need one decoder request");
}
const recipeWidths = new Set(recipeRun.files.map(({ width }) => width)).size;
const recipeFormats = new Set(recipeRun.files.map(({ format }) => format)).size;

function Opening() {
  return (
    <MonoMagazineHero
      product={PRODUCT}
      photo={opening}
      banner={banner}
      instrumentLabel={opening.alt}
      kicker={`Image processing for Rust · Preview ${RELEASE}`}
      title="Ferrisma"
      subtitle="Six images from a single decode."
      actions={
        <>
          <MonoAction href="#use" primary>
            Explore the recipe
          </MonoAction>
          <a href="#status">Try the preview&nbsp;→</a>
        </>
      }
      figures={[
        {
          value: recipeRun.files.length,
          label: `images from a single decode: ${recipeWidths} widths in ${recipeFormats} formats`,
          href: "#use",
        },
        {
          value: QUALITY_LEVELS.length,
          label: `quality levels on one scale for every format, from ${QUALITY_LEVELS[0]} to ${QUALITY_LEVELS.at(-1)}`,
          href: "#quality",
        },
        {
          value: PORTS.length,
          label: `formats whose reference codecs are translated into Rust: ${PORTS.map(({ format }) => format).join(", ")}`,
          href: "#rust",
        },
        {
          value: OUTCOMES.length,
          label: `outcomes for every part of the input: ${OUTCOMES.slice(0, -1).join(", ")} or ${OUTCOMES.at(-1)}`,
          href: "#report",
        },
      ]}
    >
      <p>
        Give the same photo a full spread on a laptop and a quick download on a phone. One Rust
        recipe makes three widths in WebP and AVIF. Ferrisma decodes the photo once and resizes each
        version in linear light from the original pixels.
      </p>
    </MonoMagazineHero>
  );
}

function Framing() {
  return (
    <MonoChapter
      id="focus"
      label="Art direction"
      bridge="Not every version keeps the shape of the photograph."
      title="Keep the hiker in the frame."
      tone="steel"
      photo={{ ...crop, position: "right" }}
      lead={
        <>
          <p>
            A wide photograph rarely keeps its shape everywhere it appears. The same picture that
            fills a banner also has to work as a square card in a grid. A square cut from the middle
            loses both edges, which is fine until the subject stands near one of them. Here, the
            hiker does.
          </p>
          <p>
            Ferrisma cuts the largest rectangle of the new shape that still contains a focus you
            choose. The focus is a point or a box in the recipe, or a region another tool, such as a
            face detector, wrote into the image’s XMP metadata. Ferrisma does not detect faces
            itself. Without a focus, it crops around the center.
          </p>
        </>
      }
    >
      <MonoSpread layout="balanced">
        <MonoExampleSwitch
          label="Square crop"
          examples={[
            {
              value: "center",
              label: "Center",
              content: (
                <img
                  className="fx-square"
                  alt="The center crop shows mountains and water but loses the hiker."
                  src={path("recipe/center.webp")}
                  loading="lazy"
                  width={800}
                  height={800}
                />
              ),
            },
            {
              value: "point",
              label: "Hiker",
              content: (
                <img
                  className="fx-square"
                  alt="The hiker in red is visible above the lake."
                  src={path("recipe/hiker.webp")}
                  loading="lazy"
                  width={800}
                  height={800}
                />
              ),
            },
          ]}
        />
        <div>
          <p>
            Switch from the center to the hiker. Two coordinates tell Ferrisma which part of the
            photograph to keep when the shape changes. Each runs from 0 to 1 across the width or the
            height, so the same point holds at any size.
          </p>
          <ArdoCodeBlock
            language="rust"
            title="Square crop · focus point"
          >{`Crop::aspect(1, 1).focus(Focus::Point {
    x: 0.84,
    y: 0.28,
})`}</ArdoCodeBlock>
          <p>
            When you ask for the focus from metadata and the image has none, Ferrisma falls back to
            the center and records that in the report, so a missed region doesn’t go unnoticed.
          </p>
        </div>
      </MonoSpread>
    </MonoChapter>
  );
}

function Codecs() {
  return (
    <MonoChapter
      id="rust"
      label="The codec workshop"
      bridge="Both files in that comparison came from encoders ported to Rust."
      title="Rust, down to the codecs."
      align="end"
      lead={
        <>
          <p>
            The reference codecs for the web’s image formats are written in C and C++. Binding them
            from Rust brings their build into yours: C and C++ compilers, CMake, and NASM for the x86
            assembly.
          </p>
          <p>
            Ferrisma translates the originals into Rust instead, each at a pinned version:
            libjpeg-turbo, libwebp, libjxl, and libavif with libaom and dav1d. The engine and its
            codecs build with Cargo, without a C compiler. Translated code still has to prove
            itself, so follow one thumbnail back to the file it came from, then see how the team
            checks the ports against their originals.
          </p>
        </>
      }
    >
      <MonoSpread layout="balanced">
        <div id="originals">
          <h3>From a JPEG to a WebP</h3>
          <p>
            A Rust port of <a href={path("codecs/jpeg")}>libjpeg-turbo</a> reads the photograph.
            Ferrisma applies its orientation and resizes in linear light, so bright and dark pixels
            mix according to their light levels. The <a href={path("codecs/webp")}>libwebp port</a>{" "}
            encodes the result.
          </p>
          <p>
            Choose <a href={path("codecs/avif")}>AVIF</a> and the writer uses the libavif and AOM
            ports. For <a href={path("codecs/jpeg-xl")}>JPEG XL</a>, the team ported libjxl.
          </p>
          <MonoActions>
            <a href={path("how-a-port-is-made")}>Follow a port from C to Rust&nbsp;→</a>
            <a href={path("guide/codec-architecture")}>
              Codec selection and execution model&nbsp;→
            </a>
          </MonoActions>
        </div>
        <div id="safety">
          <h3>How close is the translation?</h3>
          <p>
            The team runs the ports and their originals on matching inputs. The release gate calls
            for bit-for-bit agreement on corresponding scalar and SIMD paths. Each port has its own
            coverage and open work.
          </p>
          <p>
            The engine crate forbids unsafe Rust. Low-level codec code still has unsafe boundaries.
            The technical guide shows where they are and how the team checks them.
          </p>
          <a href={path("how-it-is-built#gate")}>Inspect the verification work&nbsp;→</a>
        </div>
      </MonoSpread>
    </MonoChapter>
  );
}

function Reports() {
  return (
    <MonoChapter
      id="report"
      label="Processing reports"
      bridge="The team checks the ports. Each build hands you a record of your own."
      title="What happened to the pixels?"
      lead={
        <>
          <p>
            A build produced the right files. That doesn’t tell you whether the camera’s EXIF data
            survived, what happened to an embedded color profile, or whether an HDR photograph came
            out flattened to SDR. A converter that drops what it cannot handle hands you a different
            picture without saying so.
          </p>
          <p>
            Ferrisma gives every part of the input one of three outcomes. It is carried into the
            output, it is left out and named in the report, or the job is refused with a typed
            reason. Each run also reports its own work: decoder requests, resizes and the buffers
            the engine held. Codec-internal memory remains an estimate.
          </p>
        </>
      }
    >
      <MonoSpread>
        <div id="speed">
          <h3>One read, several outputs</h3>
          <p>
            For a multi-target recipe, Ferrisma holds the area covering all requested crops in a
            shared buffer. Each resize starts there, so the smallest image never inherits blur from
            a larger thumbnail.
          </p>
          <p>
            The decoder may still need to reconstruct the full frame. Check decoder work and managed
            buffers before drawing conclusions about peak memory or speed.
          </p>
          <MonoActions>
            <a href={path("how-it-is-built#report")}>Read a report&nbsp;→</a>
            <a href={path("how-it-is-built#speed")}>See the measurements&nbsp;→</a>
          </MonoActions>
        </div>
        <div>
          <h3>When color is missing</h3>
          <p>
            Ferrisma never treats untagged color as sRGB on its own. Under the default policy, an
            upload without a color signal is refused, and the CLI names the kind and the reason on
            one line, so a script can act on it.
          </p>
          <ArdoCodeBlock language="text" wrap title="CLI · missing color signal">
            {"failure: kind=unsupported-color reason=color-signal-missing"}
          </ArdoCodeBlock>
          <p>
            For our known sRGB source, the recipe explicitly allows that assumption if the signal is
            missing. For an unknown source, check its origin first.
          </p>
          <a href={path("guide/color")}>Review color handling&nbsp;→</a>
        </div>
      </MonoSpread>
    </MonoChapter>
  );
}

export default function Home() {
  return (
    <MonoMagazine>
      <Opening />
      <MonoChapter
        id="use"
        label="Responsive images"
        bridge="Here is that recipe, and the files it writes in each format."
        title="One recipe for the whole page."
        lead={
          <>
            <p>
              A responsive page needs the same photograph several times: a small file for a phone, a
              large one for a wide screen, and each of them in more than one format. Convert them
              one at a time and every file decodes the photograph again, while the list of
              conversions has to keep up with your layout by hand.
            </p>
            <p>
              A Ferrisma recipe names every output up front: the crop, the widths and the formats.
              The engine checks it against its limits before any work starts, decodes the photograph
              once, and resizes each width from the source pixels rather than from a larger copy.
              For a new breakpoint, add one number to the list. Each run below needed a single
              decoder request.
            </p>
          </>
        }
      >
        <Recipe />
        <MonoActions>
          <a href={blob("homepage/recipe")}>Run the complete Rust example&nbsp;→</a>
          <a href={blob("homepage/app/recipe-runs.json")}>View both runs&nbsp;→</a>
        </MonoActions>
      </MonoChapter>
      <Framing />
      <MonoChapter
        id="quality"
        label="Visual quality"
        bridge="The same photograph goes to two encoders. How far apart do they look?"
        title="Look along the ridgeline."
        photo={{ ...loupe, position: "left" }}
        lead={
          <>
            <p>
              Every encoder brings its own quality scale, and the same number means something
              different in WebP than in AVIF. A pipeline that writes both leaves you guessing which
              settings match. Fine rock, still water and a soft sky make the difference easy to see.
            </p>
            <p>
              Ferrisma offers one scale for every format: Low, Medium, High and Lossless. Each level
              aims at an SSIMULACRA 2 score, a measure of how close the output looks to the source,
              and a committed calibration maps it to each encoder’s settings. Both files below use{" "}
              <code>Quality::High</code>. Drag the divider across the ridge, then compare the file
              sizes. The exact result depends on the photograph.
            </p>
          </>
        }
      >
        <Comparison />
        <MonoActions>
          <a href={path("quality-calibration")}>
            Compare five more scenes and quality levels&nbsp;→
          </a>
        </MonoActions>
      </MonoChapter>
      <Codecs />
      <Reports />
      <MonoChapter
        id="status"
        label={`Rust preview · ${RELEASE}`}
        bridge="Every result on this page started from one generated landscape."
        title="Try your own photograph."
        align="end"
        tone="steel"
        lead={
          <>
            <p>
              Your own photographs come from cameras, editors and uploads, each with color profiles
              and metadata of its own. Running Ferrisma on a few of them is the quickest way to see
              what it carries through, what it reports and what it refuses.
            </p>
            <p>
              Use the Rust API for a set of variants or the CLI for one conversion. The preview
              needs Rust 1.99 or later on Apple silicon or x86-64 GNU/Linux; Windows and other
              targets are not verified. It is experimental, and the API can change before 1.0, so
              the commands below pin the exact version.
            </p>
          </>
        }
      >
        <div className="mono-bench">
          <MonoInstall
            commands={[
              {
                label: "Rust",
                value: "rust",
                command: `cargo add ferrisma@=${RELEASE}`,
                note: (
                  <>
                    All built-in formats and ICC are enabled by default (opt out with{" "}
                    <code>--no-default-features</code> or <code>--features portable</code>). For
                    AVIF, check the{" "}
                    <a
                      href={
                        blob("docs/publishing.md") +
                        "#3-consumer-profile-requirements-of-the-avif-packages-209"
                      }
                    >
                      build profile
                    </a>
                    .
                  </>
                ),
              },
              {
                label: "CLI",
                value: "cli",
                command: `cargo install --locked --version '=${RELEASE}' --features cli ferrisma`,
                note: "Run ferrisma --version to inspect the compiled features.",
              },
            ]}
          />
        </div>
        <MonoDisclosure summary="Which files can I process?">
          <p>
            Read supported SDR JPEG, WebP, JPEG XL and AVIF images. Write still WebP, AVIF or
            experimental JPEG XL codestreams. JPEG is input only. The npm package currently reserves
            the name.
          </p>
          <a href={path("guide/supported-matrix")}>Check the format matrix&nbsp;→</a>
        </MonoDisclosure>
        <MonoActions>
          <a href={path("guide/status")}>Current status&nbsp;→</a>
          <a href={REPOSITORY}>GitHub&nbsp;→</a>
        </MonoActions>
      </MonoChapter>
      <section className="mono-close">
        <div className="mono-edition">
          <p className="mono-close-line">
            Name the files once. Ferrisma decodes the photograph once.
          </p>
          <div>
            <p>
              The guides cover the rest: supported inputs and outputs, color handling, the quality
              gate and where each codec port stands.
            </p>
            <MonoActions>
              <MonoAction primary href={path("guide/getting-started")}>
                Read the guide
              </MonoAction>
            </MonoActions>
          </div>
        </div>
      </section>
    </MonoMagazine>
  );
}
