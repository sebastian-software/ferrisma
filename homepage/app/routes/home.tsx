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
import { opening, crop, loupe } from "ferramenta-family/photography/ferrisma";
import { PRODUCT, REPOSITORY, RELEASE, path, blob } from "../ferrisma";
import { Recipe, Comparison } from "../Recipe";

export const handle = { layout: "bare" };
export const meta: ArdoMetaFunction = () => [
  { title: "Ferrisma — Responsive image processing for Rust" },
  {
    name: "description",
    content:
      "Generate multiple crops, widths and formats from one photo with a single Rust recipe. Inspect real WebP and AVIF files, compare quality and explore the codec ports.",
  },
];

function Opening() {
  return (
    <MonoMagazineHero
      product={PRODUCT}
      photo={opening}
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
      tone="graphite"
      photo={{ ...crop, position: "right" }}
      lead={
        <p>
          A square thumbnail cuts off both edges of a wide photo. Here, the most important detail
          happens to be standing on one of them.
        </p>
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
            photograph to keep when the shape changes.
          </p>
          <ArdoCodeBlock
            language="rust"
            title="Square crop · focus point"
          >{`Crop::aspect(1, 1).focus(Focus::Point {
    x: 0.84,
    y: 0.28,
})`}</ArdoCodeBlock>
          <p>
            Your editor can supply a point or a rectangle, or you can ask Ferrisma to read focus
            metadata. You decide what matters in the picture.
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
        <p>
          Follow one thumbnail back to the file it came from. The JPEG reader, the resampling
          kernels and the WebP writer all build with Cargo.
        </p>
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
          <a href={path("how-a-port-is-made")}>Follow a port from C to Rust&nbsp;→</a>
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
        <p>
          A build produced the right files. Did it read the whole photograph? What happened to the
          color profile? Ferrisma gives you a record to check.
        </p>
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
          <p>The default policy can refuse an untagged upload. Scripts can act on the reason.</p>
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
        bridge="Here is that recipe, and the six files it writes."
        title="One recipe for the whole page."
        lead={
          <p>
            Start with the widths your layout needs. Add a format and Ferrisma produces it at every
            width. For a new breakpoint, add one number to the list.
          </p>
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
              Fine rock, still water and a soft sky put different demands on an encoder. Drag the
              divider across the ridge. Then compare the file sizes.
            </p>
            <p>
              Both files use <code>Quality::High</code>. Ferrisma maps that choice to settings
              calibrated separately for each encoder. The exact result depends on the photograph.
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
        bridge="Every result on this page started from one alpine photograph."
        title="Try your own photograph."
        align="end"
        tone="graphite"
        lead={
          <p>
            Use the Rust API for a set of variants or the CLI for one conversion. The preview
            targets Rust 1.99 or later on Apple silicon and x86-64 GNU/Linux. The API can change
            before 1.0.
          </p>
        }
      >
        <MonoInstall
          commands={[
            {
              label: "Rust",
              value: "rust",
              command: `cargo add ferrisma@=${RELEASE} --features jpeg-read,webp-write,avif-write,icc`,
              note: (
                <>
                  Features for the recipe above. For AVIF, check the{" "}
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
        <MonoDisclosure summary="Which files can I process?">
          <p>
            Read supported SDR JPEG, WebP, JPEG XL and AVIF images. Write still WebP, AVIF or
            experimental JPEG XL codestreams. JPEG is input only. The npm package currently reserves
            the name.
          </p>
          <a href={path("guide/supported-matrix")}>Check the format matrix&nbsp;→</a>
        </MonoDisclosure>
        <MonoActions>
          <MonoAction href={path("guide/getting-started")} primary>
            Get started
          </MonoAction>
          <a href={path("guide/status")}>Current status&nbsp;→</a>
          <a href={REPOSITORY}>GitHub&nbsp;→</a>
        </MonoActions>
      </MonoChapter>
    </MonoMagazine>
  );
}
