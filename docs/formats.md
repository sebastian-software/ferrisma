# Image formats: lineage, mechanisms, and trade-offs

There is no single "best" raster image format. Every format makes bets along three competing axes:

- **Lossy photography:** smooth gradients, natural noise, and organic textures where throwing away imperceptible detail buys an order of magnitude in file size.
- **Lossless graphics and UI:** crisp edges, flat fills, typography, screenshots, and alpha transparency where blurring or ringing is immediately obvious and exact pixels often matter.
- **Delivery constraints:** decoder reach in browsers and apps, CPU and memory budgets for encoding and decoding, bit depth and color gamut, and whether an image can render progressively over a slow link.

Modern image formats did not appear out of thin air. They evolved in three distinct waves: the 1980s–1990s web foundations (**GIF**, **PNG**, **JPEG**), the 2010s video-keyframe adaptations (**WebP**, **AVIF**), and a dedicated still-image successor (**JPEG XL**). Understanding the shared machinery underneath them makes their trade-offs intuitive instead of a list of spec sheet trivia.

```mermaid
flowchart LR
  subgraph W1["1980s–1990s · Web foundations"]
    GIF["GIF (1987)\nPalette + LZW"]
    PNG["PNG (1996)\nRow filters + DEFLATE"]
    JPEG["JPEG (1992)\n8×8 DCT + Huffman"]
  end
  subgraph W2["2010s · Video-keyframe codecs"]
    WebP["WebP (2010)\nVP8 lossy + VP8L lossless"]
    AVIF["AVIF (2019)\nAV1 intra + ISOBMFF"]
  end
  subgraph W3["2020s · Still-image successor"]
    JXL["JPEG XL (2022)\nVarDCT + Modular + rANS"]
  end
  GIF -.-> PNG
  PNG -.-> WebP
  JPEG --> WebP
  JPEG --> AVIF
  JPEG --> JXL
  WebP --> AVIF
```

## The shared pipeline inside almost every lossy format

Despite thirty years of evolution, almost every lossy image codec follows the same four-stage pipeline:

```mermaid
flowchart TD
  RGB(["RGB pixels"]) --> Color["1. Color transform (+ optional chroma subsampling)\nSeparate brightness from color; optionally drop color resolution"]
  Color --> Transform["2. Prediction and spatial-to-frequency transform\nPredict pixels from neighbors and turn blocks into frequencies"]
  Transform --> Quant["3. Quantization — loss happens here\nRound coefficients to coarser steps; fine detail turns into zeros"]
  Quant --> Entropy["4. Entropy coding\nPack the surviving numbers and zero-runs losslessly into bits"]
  Entropy --> Out(["Compressed bitstream"])
```

Each generation of formats improved one or more of these four stages.

### 1. Color space conversion and chroma subsampling

Raw pixels usually arrive as red, green, and blue (RGB), where all three channels carry both brightness and color. Human vision, however, resolves fine spatial detail far better in brightness (luminance) than in color (chrominance).

- **YCbCr** (used by JPEG, lossy WebP, and most AVIF files) rotates RGB into one luma channel (`Y`) and two color-difference channels (`Cb`, `Cr`). Because the eye is less sensitive to color resolution, codecs often apply **chroma subsampling**: `4:4:4` keeps full color resolution, while `4:2:0` halves the width and height of `Cb` and `Cr`—quartering the color samples before compression even starts. That bargain works well on soft natural photography, but **sharp saturated graphics and red text on dark or contrasting backgrounds** pay the price: their crisp edges live primarily in the chroma channels, so halving chroma resolution smears the letter edges and produces colored halos.
- **XYB** (used by JPEG XL) steps away from analog-television YCbCr altogether. Derived from the eye's LMS cone responses with a perceptual nonlinearity, XYB decorrelates brightness, red-green, and blue-yellow sensitivity more closely to human vision. Rather than discarding three-quarters of the color grid up front with `4:2:0`, JPEG XL keeps full spatial resolution by default and lets quantization spend fewer bits on color frequencies only where the eye will not miss them.

### 2. Prediction and spatial-to-frequency transforms

Neighboring pixels in a real image are strongly correlated. Storing pixels one by one wastes space; storing *patterns* or *differences* concentrates energy into a few numbers.

- **Fixed 8×8 DCT (JPEG):** splits the image into an 8×8 grid and applies the Discrete Cosine Transform, rewriting each block as a sum of cosine waves—from the flat average brightness (**DC**) down to fine alternating ripples (**AC**).
- **Variable block transforms / VarDCT (JPEG XL):** removes the rigid 8×8 grid, choosing block sizes from 2×2 up to 256×256 (including rectangular blocks). Large smooth skies get big blocks without artificial seams; sharp edges get small blocks that contain ringing tightly.
- **Directional intra-prediction (WebP, AVIF):** borrowed directly from video codecs. Before transforming a block, the codec predicts its pixels from already-decoded neighbors above and to the left—projecting flat values, smooth gradients, or angled edges across the block. Only the **residual** (the error left over after prediction) goes through the frequency transform. Better prediction leaves smaller residuals and fewer bits to code.

### 3. Quantization (where loss actually happens)

Color transforms, prediction, and DCTs are conceptually reversible (up to rounding). **Quantization** is the stage that throws information away. Each frequency coefficient is divided by a step size and rounded to an integer.

Because the eye notices coarse contrast more readily than subtle high-frequency ripple, codecs use smaller steps for low frequencies and larger steps for high frequencies. At aggressive compression, most high-frequency coefficients round straight to zero. That is why every lossy format shows characteristic failure modes when pushed too far:

- **Blocking:** visible seams where independently quantized blocks no longer meet smoothly.
- **Ringing ("mosquito noise"):** faint ripples echoing around high-contrast edges when high frequencies needed to form a sharp step are truncated.
- **Banding:** smooth gradients collapsing into flat stair-steps when 8-bit precision and coarse DC/low-frequency steps run out of levels.
- **Texture smoothing:** fine grain, skin pores, or foliage turning waxy when high-frequency energy is zeroed out and post-filters polish away what remains.

### 4. Entropy coding

After quantization, the codec has a skewed stream of symbols: many zeros, lots of small integers (`-1`, `0`, `1`), and a few larger values. Entropy coding packs that stream losslessly as close to its information-theoretic limit as possible.

- **Huffman coding (JPEG, PNG/DEFLATE, lossless WebP):** assigns shorter bitstrings to common symbols and longer ones to rare ones. It is fast and simple, but every symbol must cost at least 1 whole bit, which leaves compression behind when a symbol (like a zero coefficient) occurs 95% of the time.
- **Arithmetic coding (lossy WebP, AVIF):** encodes an entire sequence of symbols as a sub-interval of `[0, 1)`, allowing common symbols to cost a fraction of a bit and adapting probabilities to local context (CABAC / multi-symbol arithmetic coding).
- **rANS and Brotli-family coding (JPEG XL):** Asymmetric Numeral Systems achieve arithmetic-coding efficiency with a simpler state machine that decodes much faster on modern CPUs. JPEG XL pairs rANS with learned context models and LZ77-style back-references for image data, and uses **Brotli** (which combines LZ77, context modeling, and prefix coding) for compressed container metadata boxes.

## The older web foundations

### GIF (1987) and PNG (1996): palettes, row filters, and lossless baselines

**GIF** predates the web. It stores pixels as indices into a palette of at most 256 colors and compresses the index stream with **LZW** dictionary coding. For small flat icons, simple diagrams, and short looping clips in the 1990s, that was remarkably compact. For photographs, a 256-color palette forces heavy posterization or dithering noise, which both degrades quality and defeats LZW compression.

**PNG** arrived in 1996 as a patent-free, full-color lossless replacement for GIF. Instead of a frequency transform, PNG runs a lightweight predictive **row filter** (`None`, `Sub`, `Up`, `Average`, or `Paeth`) over each scanline, replacing each byte with its difference from nearby pixels so smooth runs collapse near zero. It then feeds the filtered bytes into **DEFLATE** (LZ77 sliding-window matches plus Huffman coding). PNG supports 8- and 16-bit grayscale, RGB, and straight alpha.

PNG still matters as a reliable lossless baseline: every tool, OS, and browser reads and writes it identically, and for crisp UI screenshots or flat artwork it preserves every pixel cleanly. Neither GIF nor PNG solves photographic compression, though—camera sensor noise and continuous lighting gradients rarely repeat exact byte sequences, leaving lossless PNG files many times larger than visually indistinguishable lossy outputs.

### JPEG (1992): the photographic workhorse

**JPEG** (ISO/IEC 10918) made photography practical on the early web. Its baseline profile combines YCbCr (typically `4:2:0`), a fixed 8×8 DCT, tunable quantization tables, and Huffman entropy coding.

- **Strengths:** universal decoding across virtually every device ever shipped, fast software and hardware implementations, decades of mature encoders and tooling, and **progressive scans** that render a full-frame rough preview first and sharpen it across subsequent passes. Its independent Minimum Coded Units (MCUs) also allow partial decoding techniques such as horizontal crop bounds and half-resolution IDCT shrink-on-load.
- **Weaknesses:** web JPEG is effectively locked to 8 bits per channel (12-bit and lossless JPEG exist in the standard and niche domains, not the general web) and has **no alpha channel**. At low bitrates, the fixed 8×8 grid creates obvious blocking and edge ringing; `4:2:0` subsampling smears colored text and line art; and Huffman coding plus fixed block sizes leave substantial compression efficiency on the table compared to modern codecs.

## The video-keyframe generation

By the late 2000s, the heaviest compression research had moved into video standards. Every video codec needs strong **intra-frames** (keyframes / I-frames)—standalone pictures coded without reference to earlier frames—to start playback and support seeking. Because designing and standardizing a brand-new still-image codec takes years, the web repeatedly took a video codec's intra-frame machinery and wrapped it in an image container.

### WebP (2010): two codecs in one RIFF container

Introduced by Google, **WebP** puts two completely different compression engines inside a lightweight RIFF container:

- **Lossy WebP (`VP8 `):** borrows the intra-frame from the VP8 video codec (On2 / WebM). It uses 4×4 and 16×16 spatial intra-prediction, 4×4 DCT and Walsh-Hadamard transforms, strictly **8-bit `4:2:0` YCbCr**, an in-loop deblocking filter, and boolean arithmetic coding.
- **Lossless WebP (`VP8L`):** a dedicated lossless still-image codec unrelated to VP8 video. It chains reversible spatial prediction, cross-color decorrelation, palette indexing, 2D-aware LZ77 backward references, and canonical Huffman coding.
- **Alpha:** lossless WebP carries alpha directly; lossy WebP stores an auxiliary `ALPH` chunk compressed with VP8L alongside the lossy VP8 color frame, giving the web a single format with both lossy photography and transparency.

**Strengths:** fast encoding and decoding, universal modern browser support, consistently smaller files than JPEG at comparable web quality, and a strong lossless mode that frequently outperforms PNG on UI graphics and screenshots.

**Weaknesses:** the lossy path is stuck in 8-bit `4:2:0` YCbCr, so sharp colored text suffers chroma bleed and there is no 10-bit or HDR path. At low bitrates, small 4×4 blocks plus aggressive deblocking trade JPEG's crisp blocking for a soft, smeared look. VP8's 14-bit dimension headers cap any WebP image at **16,383 × 16,383 pixels**, and progressive rendering is weak (essentially top-to-bottom reveal rather than multi-pass refinement).

### AVIF (2019): AV1 intra-frames in an ISOBMFF container

**AVIF** (developed by the Alliance for Open Media) wraps an **AV1** video intra-frame inside an **ISOBMFF / MIAF** box container (the same container lineage as HEIF and MP4).

Compared to VP8, AV1 brings a decade of video-coding advances:

- **Flexible pixel and color representation:** 8-, 10-, and 12-bit depth; `4:2:0`, `4:2:2`, `4:4:4`, monochrome (`4:0:0`), and identity-matrix RGB; explicit CICP (`nclx`) signaling for wide color gamuts (Display P3, BT.2020) and HDR transfers (PQ, HLG); auxiliary monochrome alpha items; and grid tiling for images larger than a single AV1 frame limit.
- **Deep spatial coding:** recursive block partitions up to **128×128** superblocks (splitting down to 4×4 where detail demands it), dozens of directional intra-prediction angles plus smooth/Paeth predictors and Chroma-from-Luma (CfL) prediction, rectangular DCT/ADST/identity transforms, and multi-symbol arithmetic coding.
- **In-loop cleanup and grain synthesis:** **CDEF** (Constrained Directional Enhancement Filter) and loop-restoration filters (Wiener and self-guided filters) remove ringing along edges, while **film-grain synthesis** lets encoders strip photographic grain before compression and transmit a compact noise model for the decoder to re-apply.

**Strengths:** state-of-the-art compression efficiency, particularly at low-to-medium web bitrates; native 10- and 12-bit precision (which curbs gradient banding even for SDR sources) and wide-gamut/HDR signaling; and broad modern browser support across Chromium, Firefox, and Safari.

**Weaknesses:** significantly heavier encoding CPU cost—searching across huge block partition trees, prediction modes, and transform combinations takes real compute, especially at slow speed presets. Its ISOBMFF/MIAF container carries intricate rules around item properties (`irot`, `imir`, `clap`), grid tiles, essential properties, and ICC-versus-`nclx` precedence. Progressive decoding is rarely usable in practice (most AVIF files require decoding the full frame before display), and at aggressive compression the loop filters can polish away fine organic textures such as skin, hair, or foliage.

## The dedicated still-image successor

### JPEG XL (2021–2022): built from scratch for still images

Video keyframes make compromises for motion coding, real-time hardware pipelines, and fixed broadcast bit depths. **JPEG XL** (ISO/IEC 18181, developed by the JPEG committee by combining Google's Pik and Cloudinary's FUIF) stepped back and asked what a codec looks like when designed purely for still images.

Inside a single codestream, JPEG XL provides two complementary coding modes:

- **VarDCT (lossy):** uses variable DCT block sizes from 2×2 up to 256×256 inside the perceptual **XYB** color space, guided by an adaptive quantization field that allocates bits according to local psychovisual masking. Because still images often mix photos with text, illustrations, and grain, VarDCT adds dedicated still-image tools: **patches** (reusing recurring glyphs or UI shapes), **splines** (coding thin curved strokes parametrically), and **noise synthesis**.
- **Modular (lossless, near-lossless, and extra channels):** codes integer channels using reversible prediction, a **Squeeze** wavelet transform (which splits an image into progressively finer sub-bands so even *lossless* files can render progressively), and **MA-tree** (Meta-Adaptive) context modeling feeding **rANS** entropy coding. Extra channels such as alpha can be coded with Modular alongside a VarDCT color image.

JPEG XL also includes a unique migration feature: **lossless JPEG transcoding**. An encoder can unpack an existing 8-bit JPEG's quantized DCT coefficients and re-pack them with JPEG XL's context modeling and rANS (optionally keeping a small `jbrd` reconstruction box). On typical photographic JPEGs, this trims file sizes by roughly 20% while remaining **bit-exact**—the original JPEG byte stream can be reconstructed without re-quantizing a single pixel.

**Strengths:** remarkable breadth. One format scales smoothly from tiny thumbnails to high-fidelity photography, 16-bit integer and floating-point HDR, lossless archival, and huge canvases. At medium-to-high quality, VarDCT preserves fine texture naturally without video-style loop-filter smoothing. It supports true progressive decoding (low-resolution DC preview refining smoothly to full detail) and fast software decoding.

**Weaknesses:** browser ecosystem fragmentation remains its biggest practical hurdle—Safari ships JPEG XL support, while Chromium and Firefox support has remained uneven, so web pipelines cannot rely on JPEG XL alone for public delivery. Encoding large frames also consumes substantial working memory compared to simpler formats, a cost Ferrisma tracks explicitly in its managed memory budget.

## At-a-glance comparison

Ferrisma focuses on **still images** with explicit color handling: SDR by default (no silent ICC guessing, HDR refused by default), with opt-in BT.2100 PQ/HLG pass-through or SDR tone mapping ([ADR-0047](adr/0047-hdr-pq-hlg-tone-mapping-and-reference-white.md)), opt-in AVIF-to-AVIF native planar YUV crop and resize ([ADR-0046](adr/0046-chroma-aware-native-avif-yuv-pipeline.md)), and upright orientation applied before crop. See the [supported matrix](supported-matrix.md) for every accepted and rejected case, backend, and feature flag.

| Format | Origin / base | Lossy core | Lossless core | Color / bit depth | Alpha | Progressive | Typical strengths | Typical weaknesses | Support in Ferrisma |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **JPEG** (1992) | ISO/ITU still-image standard | YCbCr (usually 4:2:0), fixed 8×8 DCT, Huffman | Niche standard mode (not on web) | 8-bit SDR in web practice | None | Multi-scan progressive (widely supported) | Universal decode, very fast, mature ecosystem, partial/MCU crop & shrink-on-load | No alpha, 8-bit ceiling, 8×8 blocking & ringing at low bitrates, chroma bleed on text | **Read & opt-in write** ([`libjpeg-turbo-rs`](../codecs/libjpeg-turbo-rs/README.md) read, 8-bit RGB & gray SDR, CMYK refused; opt-in `jpeg-write` via `ferrisma-jpeg-enc`, Baseline `SOF0` default or Progressive `SOF2`, 8-bit SDR RGB, alpha refused; [ADR-0053](adr/0053-jpeg-output-and-ferrisma-jpeg-enc.md)) |
| **PNG** (1996) | W3C / ISO lossless web format | None | Row filters (Sub/Up/Avg/Paeth) + DEFLATE | 1–16-bit gray, RGB, palette | Straight alpha | Adam7 interlace (coarse 7-pass) | Universal lossless baseline, crisp UI/screenshots, simple semantics | Huge files for photographs; slower/larger than VP8L or Modular on many graphics | **Not supported** (neither read nor write; use WebP or JPEG XL for lossless output) |
| **WebP** (2010) | Google; VP8 video I-frame + VP8L in RIFF | 8-bit 4:2:0 YCbCr, 4×4/16×16 intra-pred, 4×4 DCT, boolean arithmetic | VP8L (spatial/color transforms, palette, LZ77, Huffman) | 8-bit SDR only | Straight (`ALPH` chunk for lossy; native in VP8L) | Weak (top-to-bottom scanlines) | Fast encode & decode, universal browser support, smaller than JPEG, strong lossless mode | Lossy locked to 8-bit 4:2:0, blurring at low bitrates, 16,383 px dimension cap | **Read & write** ([`libwebp-rs`](../codecs/libwebp-rs/README.md)); 8-bit SDR stills, lossy & lossless, straight alpha; animation refused |
| **AVIF** (2019) | AOMedia; AV1 video I-frame in ISOBMFF/MIAF | Up to 128×128 partitions, directional intra-pred, DCT/ADST, CDEF/loop filters, multi-symbol arithmetic | AV1 lossless mode (uncommon in web delivery) | 8/10/12-bit; 4:2:0, 4:2:2, 4:4:4, gray; CICP/wide gamut/HDR | Auxiliary AV1 item (straight or premultiplied) | Limited in practice (usually full-frame) | Best-in-class compression at low-to-medium bitrates, 10/12-bit & HDR/wide gamut, wide browser support | Heavy encode CPU cost, complex container/metadata rules, texture smoothing at low bitrates | **Read & write** ([`libavif-rs`](../codecs/libavif-rs/README.md), macOS ARM64 & GNU Linux x86-64); 8/10/12-bit SDR stills and opt-in 10/12-bit PQ/HLG HDR (preserve or tone-map; refused by default), 4:4:4/4:2:2/4:2:0 output, opt-in native YUV crop & resize; animation refused |
| **JPEG XL** (2021–2022) | JPEG committee / libjxl (Pik + FUIF) | VarDCT (2×2–256×256), perceptual XYB, adaptive quant, splines/patches/noise, rANS | Modular (Squeeze wavelet, MA-tree + rANS) + lossless JPEG recompression | Up to 16-bit int & float; wide gamut & HDR | Extra Modular channel (straight or premultiplied) | True progressive (VarDCT & Modular Squeeze) | Scales from web thumbnails to 16-bit/lossless archival, clean high-quality texture fidelity, fast software decode | Uneven browser support (Safari yes; Chromium/Firefox fragmented), higher encoder memory on large frames | **Read & write** ([`libjxl-rs`](../codecs/libjxl-rs/README.md)); 1–16-bit int SDR and opt-in PQ/HLG HDR input (refused by default), 8–16-bit lossy (patches off) & lossless output (10–16-bit for preserved HDR); animation, float samples & CMYK refused |

## Choosing formats in a modern pipeline

Once you know what each format optimizes for, picking outputs becomes straightforward:

- **Responsive web delivery (`AVIF` + `WebP`):** For public websites, pair **AVIF** as the primary `<picture>` source with **WebP** as the universal fallback. AVIF delivers the strongest compression at typical photographic web bitrates and supports 10-bit output for cleaner gradients; WebP covers every remaining browser quickly and handles both lossy photos and lossless transparent graphics. Keeping JPEG as a delivery target is usually only necessary for legacy clients or environments like email that still lack WebP support.
- **Lossless UI, diagrams, and transparency:** Use **lossless WebP** (`VP8L`) when delivering exact pixels to browsers—it preserves sharp edges and straight alpha without `4:2:0` chroma bleed and usually shrinks files well below PNG. Use **lossless JPEG XL** (`Modular`) when you control the decoder or need more than 8 bits per channel.
- **Archival, intermediates, and high-fidelity photography:** **JPEG XL** fits best where fidelity, bit depth, and clean high-frequency texture matter more than universal browser decoding. Lossy VarDCT at low Butteraugli distance preserves fine photographic detail without video-codec loop-filter smoothing, and Modular handles 8- to 16-bit lossless storage cleanly.

### Why Ferrisma abstracts formats behind `Recipe` and one quality scale

In a multi-format pipeline, the hardest operational problem is rarely choosing *which* formats to emit—it is keeping visual quality consistent across them. Encoder quality scales are incompatible by design:

- WebP lossy runs from `1` to `100` on libwebp's scale (default `75`).
- AVIF through libavif/AOM runs from `0` to `100` across 64 quantizer steps (default `60`)—and even within AVIF, two different encoders at quality `80` do not produce matching visual quality.
- JPEG XL VarDCT uses **Butteraugli distance** (default `1.0`), where *lower* numbers mean *higher* quality.

Asking application developers or build tools to hand-tune separate numbers for every format and viewport density leads to either bloated files or mismatched quality between a user's AVIF and WebP variants.

Ferrisma's [`Recipe`](adr/0045-recipe-api.md) API addresses this in two ways:

1. **One perceptual quality scale:** Instead of raw codec numbers, a recipe selects a format-independent `Quality` tier (`Low`, `Medium`, `High`, `Lossless`) anchored to **SSIMULACRA 2** score targets (~60, ~75, ~85, and 100 for mathematically lossless). A deterministic lookup table—measured across five image classes with `scripts/calibrate-quality.py` ([calibration report](benchmarks/quality-calibration-2026-12-08.md))—maps each tier to concrete encoder settings per format so the same recipe produces the same bytes across platforms. For high-DPI responsive layouts (`Layout::css(...).densities([1, 2, 3])`), the mapping applies density-aware compression—"quality as displayed"—so 2× and 3× targets reach the target perceptual quality at their displayed CSS size while cutting Retina file sizes dramatically compared to reusing 1× settings.
2. **Decode once, fan out cleanly:** A single `Recipe` describes all crops, widths, and output formats (`AVIF`, `WebP`, `JPEG XL`) up front. The planner validates limits before allocating, decodes the source once, resamples in linear light with explicit color semantics ([color contract](design/color-management-contract.md)), and writes every requested target.

When a pipeline needs direct codec controls—such as explicit AVIF `4:2:0` vs. `4:4:4` chroma, 10-bit depth, AOM speed, WebP method, or a specific JPEG XL Butteraugli distance—Ferrisma keeps each encoder's native settings reachable through typed overrides (`AvifOptions`, `WebpOptions`, `JpegXlOptions`) without pretending those scales are interchangeable ([ADR-0043](adr/0043-formats-behave-alike.md)). For CLI usage and supported options, see [getting started](getting-started.md) and the [architecture sketch](architecture.md).
