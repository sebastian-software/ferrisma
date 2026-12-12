# Changelog

## [0.3.0](https://github.com/sebastian-software/ferrisma/compare/ferrisma-v0.2.0...ferrisma-v0.3.0) (2026-12-11)


### Features

* **avif:** add opt-in chroma-aware native AVIF YUV pipeline ([#57](https://github.com/sebastian-software/ferrisma/issues/57)) ([#389](https://github.com/sebastian-software/ferrisma/issues/389)) ([0867b00](https://github.com/sebastian-software/ferrisma/commit/0867b00f04a6154b585e568dc1f5c3e09510598c))
* **avif:** add safe Rust API with explicit allocation and callback ownership ([#383](https://github.com/sebastian-software/ferrisma/issues/383)) ([48bcdba](https://github.com/sebastian-software/ferrisma/commit/48bcdba694cd3f3d1fd6d3297f608bd8be42af38))
* **avif:** validate AOM encode-only and decode-only configurations ([#390](https://github.com/sebastian-software/ferrisma/issues/390)) ([c8dc26e](https://github.com/sebastian-software/ferrisma/commit/c8dc26ec68eb34bebdfae1fdd01bc52b478a5b1d))
* **hdr:** add opt-in PQ and HLG tone mapping and reference white ([#28](https://github.com/sebastian-software/ferrisma/issues/28)) ([#395](https://github.com/sebastian-software/ferrisma/issues/395)) ([d45d6d6](https://github.com/sebastian-software/ferrisma/commit/d45d6d669cfa6122a1065cb308a21288a34f7ae0))
* **hdr:** add PQ/HLG HDR pass-through, HLG reference mode, and HDR metadata reporting ([#437](https://github.com/sebastian-software/ferrisma/issues/437)) ([45a0f51](https://github.com/sebastian-software/ferrisma/commit/45a0f510dfa6751b909ac9ffe811c09cd5fd4355)), closes [#28](https://github.com/sebastian-software/ferrisma/issues/28)
* **homepage:** enable Ardo syntax highlighting on TSX routes and Ferrigura Mermaid diagrams ([7c113eb](https://github.com/sebastian-software/ferrisma/commit/7c113ebea6127f24103fd57caf464924bf5c49d6))
* **homepage:** expand quality calibration explorer with 5 crisp specimens, JPEG baseline, and split slider ([7358f4c](https://github.com/sebastian-software/ferrisma/commit/7358f4c2898dd833c6c09e10b9ef32d6a017202c))
* **jxl:** complete VarDCT encoder across efforts e1-e11 and all distances ([#405](https://github.com/sebastian-software/ferrisma/issues/405)) ([ff17c19](https://github.com/sebastian-software/ferrisma/commit/ff17c197dec4bb13fa1b846d593d4a88ff405e99)), closes [#112](https://github.com/sebastian-software/ferrisma/issues/112)
* **jxl:** implement general Modular encoding and patch dictionary ([#114](https://github.com/sebastian-software/ferrisma/issues/114)) ([#398](https://github.com/sebastian-software/ferrisma/issues/398)) ([6a92f44](https://github.com/sebastian-software/ferrisma/commit/6a92f443415f238d8515d3f3fcc3119a4258ccb7))
* **jxl:** port effort-1 fast lossless encoder ([#111](https://github.com/sebastian-software/ferrisma/issues/111)) ([#387](https://github.com/sebastian-software/ferrisma/issues/387)) ([cd3aa5b](https://github.com/sebastian-software/ferrisma/commit/cd3aa5bef2c1f70416bba563060ea7dc8b58b41b))
* **jxl:** support color profiles, ICC, CMYK and HDR input in encoder ([#393](https://github.com/sebastian-software/ferrisma/issues/393)) ([84fdd50](https://github.com/sebastian-software/ferrisma/commit/84fdd50dca33eb778fb84be41c5bcd86460b8cc6))
* **libjxl:** complete encoder step 10 animation, layers, and multi-frame input ([#458](https://github.com/sebastian-software/ferrisma/issues/458)) ([f825e1d](https://github.com/sebastian-software/ferrisma/commit/f825e1def374440623b28760d9b997eb442eb7d5))
* **libjxl:** complete encoder step 13 parallel runner, allocator, stats, and debug hooks ([#461](https://github.com/sebastian-software/ferrisma/issues/461)) ([570904b](https://github.com/sebastian-software/ferrisma/commit/570904b982eb5f16b02cafeb5ac9a4acd8bc1756))
* **libjxl:** complete encoder step 2 streaming VarDCT, PermuteGroups, and upstream gates ([#447](https://github.com/sebastian-software/ferrisma/issues/447)) ([31b4472](https://github.com/sebastian-software/ferrisma/commit/31b4472640ceb07e2ba8581dd1a810984b40048d)), closes [#117](https://github.com/sebastian-software/ferrisma/issues/117)
* **libjxl:** complete encoder step 4 alpha and extra channels with VarDCT ([#438](https://github.com/sebastian-software/ferrisma/issues/438)) ([b6046ff](https://github.com/sebastian-software/ferrisma/commit/b6046ff9cc2b3c14d6489c7171b12d830fa88d01)), closes [#115](https://github.com/sebastian-software/ferrisma/issues/115)
* **libjxl:** complete encoder step 9 progressive VarDCT encoding ([#457](https://github.com/sebastian-software/ferrisma/issues/457)) ([b59e968](https://github.com/sebastian-software/ferrisma/commit/b59e9688acd47a261fe46e0fef49847e94f76029))
* **libjxl:** complete partial source-map units and document module boundaries ([#449](https://github.com/sebastian-software/ferrisma/issues/449)) ([474a9c8](https://github.com/sebastian-software/ferrisma/commit/474a9c8f7a65a2bc8ddbbb8e86cef3c7c01fab75))
* **libjxl:** export encoder C ABI (encode.h) and complete step 14 inventory ([#462](https://github.com/sebastian-software/ferrisma/issues/462)) ([7417783](https://github.com/sebastian-software/ferrisma/commit/7417783b0b6279c3a88f6d1067d338ffc1f7da9e))
* **libjxl:** port pinned Brotli encoder (qualities 0-11, byte-exact) ([#459](https://github.com/sebastian-software/ferrisma/issues/459)) ([ac370c0](https://github.com/sebastian-software/ferrisma/commit/ac370c0ba576e34b78246ca3c47960996c5799d7))
* **libjxl:** wire brob Brotli boxes and complete encoder step 12 JPEG recompression ([#460](https://github.com/sebastian-software/ferrisma/issues/460)) ([50a26e8](https://github.com/sebastian-software/ferrisma/commit/50a26e8e24a7688ac12c0ee19dc9a589198d45ec))
* **report:** estimate and report codec-internal memory boundaries ([#376](https://github.com/sebastian-software/ferrisma/issues/376)) ([a8665e6](https://github.com/sebastian-software/ferrisma/commit/a8665e6023f2dfeb88035579651e6f04ae2fb607))


### Bug Fixes

* **avif:** declare ABI probe prototypes and split dav1d fuzz smoke jobs ([#428](https://github.com/sebastian-software/ferrisma/issues/428)) ([314bccd](https://github.com/sebastian-software/ferrisma/commit/314bccd1be2f7ebf71f9e04db79ed1c6cfa7571d))
* **avif:** enforce max_input_pixels on alpha items and AV1 frame-size overrides ([#535](https://github.com/sebastian-software/ferrisma/issues/535)) ([b192e6d](https://github.com/sebastian-software/ferrisma/commit/b192e6d931edfa899a86834bb907d846c5d35cf4))
* **avif:** fail closed on unconfirmed AOM golden outputs and restore PR C check ([#561](https://github.com/sebastian-software/ferrisma/issues/561)) ([092d021](https://github.com/sebastian-software/ferrisma/commit/092d02121b1efa267986d0094d7c10c5da0024e7))
* **avif:** parse demangled GNU ld --cref symbols in Linux ASan check ([#427](https://github.com/sebastian-software/ferrisma/issues/427)) ([7291428](https://github.com/sebastian-software/ferrisma/commit/7291428a94f96d4930358912fe969d20242236a3))
* **bench:** raise rustc version probe timeout in benchmark history runner ([#481](https://github.com/sebastian-software/ferrisma/issues/481)) ([4993ff0](https://github.com/sebastian-software/ferrisma/commit/4993ff0dcf52c6d4e2bd8bf4f7d06d8fa4f1a659))
* **cms:** validate ICC profile class and PCS and upgrade moxcms to 0.9.2 ([#446](https://github.com/sebastian-software/ferrisma/issues/446)) ([c2ca60a](https://github.com/sebastian-software/ferrisma/commit/c2ca60a0cbb9ca07a6c534d07ea0749f757fc1f7)), closes [#13](https://github.com/sebastian-software/ferrisma/issues/13)
* **codecs:** report codec allocation and thread-spawn failures as ResourceExhausted ([#558](https://github.com/sebastian-software/ferrisma/issues/558)) ([c2d5fe3](https://github.com/sebastian-software/ferrisma/commit/c2d5fe3873b9032d732e867140d044438a7435e9))
* **dav1d:** read lf.level byte-by-byte in SIMD loopfilters to avoid 4:2:0 race ([#574](https://github.com/sebastian-software/ferrisma/issues/574)) ([d156cc4](https://github.com/sebastian-software/ferrisma/commit/d156cc45804e0ab80ed2d8f277bbe57c08e6829e)), closes [#573](https://github.com/sebastian-software/ferrisma/issues/573)
* **jxl:** enforce per-frame pixel, layer count, and codec memory limits ([#488](https://github.com/sebastian-software/ferrisma/issues/488)) ([#555](https://github.com/sebastian-software/ferrisma/issues/555)) ([aa874b1](https://github.com/sebastian-software/ferrisma/commit/aa874b16b99d54ea80c9599e2e229340b1a283fe))
* **jxl:** resolve Miri provenance and Stacked Borrows findings in brotli and test helpers ([#381](https://github.com/sebastian-software/ferrisma/issues/381)) ([7c831d8](https://github.com/sebastian-software/ferrisma/commit/7c831d8c8f885e953493d93088a146be78a46e48)), closes [#94](https://github.com/sebastian-software/ferrisma/issues/94)
* **jxl:** resolve nightly audit, testdata, allocator order, and ubsan parity failures ([#483](https://github.com/sebastian-software/ferrisma/issues/483)) ([53c2ba7](https://github.com/sebastian-software/ferrisma/commit/53c2ba759d7a6b3438aeb5bd8067bcd0ca42ead7))
* **jxl:** support Linux ARM64 NEON dispatch and scope enc_fast_lossless UBSan ignorelist ([#430](https://github.com/sebastian-software/ferrisma/issues/430)) ([5b11dcb](https://github.com/sebastian-software/ferrisma/commit/5b11dcbef9aeb2ceac9b3df7b3b69abb29e0814f))
* **libavif:** guard Decoder::reset and clear stale parsed state on IO changes ([#534](https://github.com/sebastian-software/ferrisma/issues/534)) ([42d2284](https://github.com/sebastian-software/ferrisma/commit/42d228448d80d929ada4c9f1716d77ba6f458237))
* **libjxl:** enable 32-bit compilation and ILP32 C ABI layout assertions ([#455](https://github.com/sebastian-software/ferrisma/issues/455)) ([7928297](https://github.com/sebastian-software/ferrisma/commit/7928297a62ade42d4117901118cf7f11ae3809f7)), closes [#453](https://github.com/sebastian-software/ferrisma/issues/453)
* **libjxl:** enforce release bounds checks in fast-lossless SIMD and adapter APIs ([#538](https://github.com/sebastian-software/ferrisma/issues/538)) ([a283c4b](https://github.com/sebastian-software/ferrisma/commit/a283c4b2a52202868e0b4302461191fe8f64a3ce))
* **pipeline:** gate native_yuv and feature-specific helpers for docs.rs clippy ([#509](https://github.com/sebastian-software/ferrisma/issues/509)) ([#557](https://github.com/sebastian-software/ferrisma/issues/557)) ([b0cb6b0](https://github.com/sebastian-software/ferrisma/commit/b0cb6b001a0ce513f1ab49992e4d5bd8b808c2c5))
* **pipeline:** unblock and propagate worker panics as Internal ([#490](https://github.com/sebastian-software/ferrisma/issues/490)) ([#556](https://github.com/sebastian-software/ferrisma/issues/556)) ([5e20dd3](https://github.com/sebastian-software/ferrisma/commit/5e20dd33dfd7eecb156dc9446117e5d9bd218ed0))
* **recipe:** clamp XMP focus slice caps to UTF-8 char boundaries ([#554](https://github.com/sebastian-software/ferrisma/issues/554)) ([5ca6436](https://github.com/sebastian-software/ferrisma/commit/5ca6436c7f7b6af7dda10d523c49e2f782529bf2)), closes [#489](https://github.com/sebastian-software/ferrisma/issues/489)
* **recipe:** refuse no-op recipe settings in validation (ADR-0042) ([#559](https://github.com/sebastian-software/ferrisma/issues/559)) ([e3d01d0](https://github.com/sebastian-software/ferrisma/commit/e3d01d00b31b9b45954fb283709820a74217b778))
* **recipe:** report recipe I/O failures as ProcessingErrorKind::Io with source ([#560](https://github.com/sebastian-software/ferrisma/issues/560)) ([7128d0f](https://github.com/sebastian-software/ferrisma/commit/7128d0f47e7a858419243551b83efae6c6736151)), closes [#494](https://github.com/sebastian-software/ferrisma/issues/494)
* **webp:** match upstream x86 SIMD lossless_enc tail behavior in observation 496 ([#482](https://github.com/sebastian-software/ferrisma/issues/482)) ([b03b084](https://github.com/sebastian-software/ferrisma/commit/b03b0842e13a6a163dfaeabb6400f23b64220be4)), closes [#463](https://github.com/sebastian-software/ferrisma/issues/463) [#464](https://github.com/sebastian-software/ferrisma/issues/464) [#465](https://github.com/sebastian-software/ferrisma/issues/465)


### Performance Improvements

* **aom:** reduce translation overheads from bitfields and zero-init locals ([#380](https://github.com/sebastian-software/ferrisma/issues/380)) ([15c75ed](https://github.com/sebastian-software/ferrisma/commit/15c75edf06474e8fe38ea21ad2377dbf9bd5f2d0)), closes [#121](https://github.com/sebastian-software/ferrisma/issues/121)
* **bench:** add Butteraugli opinion, non-sRGB ICC checks, and 2026-12-09 quality corpus record ([#424](https://github.com/sebastian-software/ferrisma/issues/424)) ([a062acb](https://github.com/sebastian-software/ferrisma/commit/a062acb4fb907cb62660dfd5665553585022dd68))
* **bench:** complete 4-tool sharp/vips/avifenc quality comparison corpus ([#448](https://github.com/sebastian-software/ferrisma/issues/448)) ([bd1b84e](https://github.com/sebastian-software/ferrisma/commit/bd1b84e295646b283a37fe9cd0849e8ed7d860ea))
* **bench:** record 2026-12-08 three-column comparison and fix script flags ([#404](https://github.com/sebastian-software/ferrisma/issues/404)) ([d4fb918](https://github.com/sebastian-software/ferrisma/commit/d4fb918d3ffd62ec14175efa56f1bb9bff07b313))
* **decoders:** measure stage costs and managed vs opaque RSS boundaries ([#422](https://github.com/sebastian-software/ferrisma/issues/422)) ([e377cb1](https://github.com/sebastian-software/ferrisma/commit/e377cb18dc24445aa95d2e7ef0c31558050ae60d))
* **gpu:** measure wgpu resampling experiment and record ADR-0048 ([#403](https://github.com/sebastian-software/ferrisma/issues/403)) ([87d5859](https://github.com/sebastian-software/ferrisma/commit/87d58590d6a914da37da9f2fe8236c68cd4c0b7b))
* **hdr:** cut HDR tone-mapping and 10/12-bit output time by 4x-22x ([#577](https://github.com/sebastian-software/ferrisma/issues/577)) ([81da515](https://github.com/sebastian-software/ferrisma/commit/81da515d86ce30faae73a8855bbf374b07a05903))
* **jpeg:** cut shared decoder, NEON IDCT, and SIMD row-loop overhead ([#386](https://github.com/sebastian-software/ferrisma/issues/386)) ([6240145](https://github.com/sebastian-software/ferrisma/commit/6240145a914001507586ced9fb164523c6dcefdb)), closes [#76](https://github.com/sebastian-software/ferrisma/issues/76)
* **jpeg:** eliminate bounds checks, spills, and transpose bloat in AVX2 kernels ([#397](https://github.com/sebastian-software/ferrisma/issues/397)) ([734ebc8](https://github.com/sebastian-software/ferrisma/commit/734ebc85f18b2a4125f75200671af3638a355d5d)), closes [#74](https://github.com/sebastian-software/ferrisma/issues/74)
* **jpeg:** optimize AVX2 kernels and shared decoder and record native x86-64 benchmark ([#450](https://github.com/sebastian-software/ferrisma/issues/450)) ([757c359](https://github.com/sebastian-software/ferrisma/commit/757c359231b16d24c3baff57b893ccc0b1d909a9))
* **jpeg:** optimize shared Huffman, progressive, and row-buffer decoder paths ([#432](https://github.com/sebastian-software/ferrisma/issues/432)) ([fe67208](https://github.com/sebastian-software/ferrisma/commit/fe67208bec09335c4a1ee47c90e8306d9d330bcc)), closes [#76](https://github.com/sebastian-software/ferrisma/issues/76)
* **jpeg:** parallelize restart-interval, baseline, and progressive decode ([#392](https://github.com/sebastian-software/ferrisma/issues/392)) ([752c0e4](https://github.com/sebastian-software/ferrisma/commit/752c0e473569c13b12fb535a348544ff5b90303f))
* **recipe:** share resized intermediates across formats and document cache vs recompute experiment ([#378](https://github.com/sebastian-software/ferrisma/issues/378)) ([84afae6](https://github.com/sebastian-software/ferrisma/commit/84afae60a7db40770523749beb0964b37716cf80)), closes [#45](https://github.com/sebastian-software/ferrisma/issues/45)
* **webp:** hoist bounds checks in lossless, yuv, and alpha SIMD kernels ([#384](https://github.com/sebastian-software/ferrisma/issues/384)) ([65d5ec1](https://github.com/sebastian-software/ferrisma/commit/65d5ec176271a07a9ceef86153b505b0302cbc78)), closes [#77](https://github.com/sebastian-software/ferrisma/issues/77)
* **webp:** optimize remaining x86 SIMD DSP and SharpYUV kernels ([#426](https://github.com/sebastian-software/ferrisma/issues/426)) ([79c1095](https://github.com/sebastian-software/ferrisma/commit/79c1095fa7242bce76a29a42f86e4530253a073c)), closes [#77](https://github.com/sebastian-software/ferrisma/issues/77)
* **webp:** resolve remaining slow x86 SIMD rows and record native benchmark ([#451](https://github.com/sebastian-software/ferrisma/issues/451)) ([bac414f](https://github.com/sebastian-software/ferrisma/commit/bac414f6e1c05ff00777a8ba16657e17e7c469d2))

## [0.2.0](https://github.com/sebastian-software/ferrisma/compare/2d88b09b776fd3bb2e9e7bfb20babbb05db362ae...ferrisma-v0.2.0) (2026-12-08)


### Features

* **jpeg:** opt in to half-resolution thumbnail decoding ([#345](https://github.com/sebastian-software/ferrisma/issues/345)) ([c816ba7](https://github.com/sebastian-software/ferrisma/commit/c816ba747b41294b1be94ec93172458da882da48))
* **jxl:** pass the encoder's parallel runner to its schedules ([#338](https://github.com/sebastian-software/ferrisma/issues/338)) ([1495ff3](https://github.com/sebastian-software/ferrisma/commit/1495ff305dda600ef5d64776700bcf391067b880))
* **jxl:** port the gain map bundle API of gain_map.h ([#335](https://github.com/sebastian-software/ferrisma/issues/335)) ([b4fc492](https://github.com/sebastian-software/ferrisma/commit/b4fc492801925c6ead12efd62708309fea7a5e9c))
* **jxl:** port the one-shot BrotliDecoderDecompress entry ([#331](https://github.com/sebastian-software/ferrisma/issues/331)) ([c9d8440](https://github.com/sebastian-software/ferrisma/commit/c9d84406afae39eacce3d0617ff176b990a35de0))
* **pipeline:** add cancellation and enforce encoded output limits earlier ([#314](https://github.com/sebastian-software/ferrisma/issues/314)) ([9e1de42](https://github.com/sebastian-software/ferrisma/commit/9e1de425b3a0109b30f5f1dbbd984bb3f00d59a8))
* **recipe:** implement ADR-0045 Recipe API with single-decode planner ([d349a6c](https://github.com/sebastian-software/ferrisma/commit/d349a6c5fce61140d288b5499ef9455229ee0635))
* **resize:** support named cover crop anchors ([#312](https://github.com/sebastian-software/ferrisma/issues/312)) ([87fed4f](https://github.com/sebastian-software/ferrisma/commit/87fed4fcd1b94759b30d1563129942c6c4a52eeb))
* **site:** adopt the shared Ferrisma identity ([#309](https://github.com/sebastian-software/ferrisma/issues/309)) ([0f0ec4a](https://github.com/sebastian-software/ferrisma/commit/0f0ec4a9be8e446fde94a95c76ec14de988bc8b3))
* **webp:** let encoder_threads turn on libwebp's thread level ([#333](https://github.com/sebastian-software/ferrisma/issues/333)) ([9b96c98](https://github.com/sebastian-software/ferrisma/commit/9b96c986c78ff39fe54275e50df376f7e9777f50))


### Bug Fixes

* **avif:** refuse mismatched alpha orientation ([#319](https://github.com/sebastian-software/ferrisma/issues/319)) ([8e88105](https://github.com/sebastian-software/ferrisma/commit/8e88105c5d9d8bde22ae779688687ac01117c0be))
* **cli:** replace converted images atomically ([#308](https://github.com/sebastian-software/ferrisma/issues/308)) ([0828216](https://github.com/sebastian-software/ferrisma/commit/082821676450163c41c4d14be0addea4b0d4e74c))
* **jpeg:** limit scans during bounded decoding ([#315](https://github.com/sebastian-software/ferrisma/issues/315)) ([3d50a90](https://github.com/sebastian-software/ferrisma/commit/3d50a902cccf44fb02d777a424d3d79408b7a17c))
* **jxl:** preserve 64-bit XR conversion in skcms ([#342](https://github.com/sebastian-software/ferrisma/issues/342)) ([f601985](https://github.com/sebastian-software/ferrisma/commit/f601985c9f7867f7fa56b464d363b74957ec7d14))
* **jxl:** reduce unoptimized AVX2 DCT stack frames ([#317](https://github.com/sebastian-software/ferrisma/issues/317)) ([b73b9da](https://github.com/sebastian-software/ferrisma/commit/b73b9daa801f107e56a91ec505ec22177a0ddfd8))


### Performance Improvements

* **jxl:** run encoder heuristic tiles concurrently ([#341](https://github.com/sebastian-software/ferrisma/issues/341)) ([fa4708f](https://github.com/sebastian-software/ferrisma/commit/fa4708fb0f05cc991e222697cb4f0ab94e2b9f02))
* **jxl:** use encoder threads for lossy output ([#346](https://github.com/sebastian-software/ferrisma/issues/346)) ([573008c](https://github.com/sebastian-software/ferrisma/commit/573008c65156f249167df148be6079c97a533a54))
* **webp:** inline the NEON inverse transform helper ([#358](https://github.com/sebastian-software/ferrisma/issues/358)) ([3ba5b6c](https://github.com/sebastian-software/ferrisma/commit/3ba5b6c12f1f34cf8f9977dd7571b27838468999))
* **webp:** retain fewer RGB rows for low crops ([#316](https://github.com/sebastian-software/ferrisma/issues/316)) ([f52e7d2](https://github.com/sebastian-software/ferrisma/commit/f52e7d26342cbaabe23751b3dc556c6959f0f2de))
* **webp:** retain only requested RGB and RGBA crop pixels ([#318](https://github.com/sebastian-software/ferrisma/issues/318)) ([92cd3b9](https://github.com/sebastian-software/ferrisma/commit/92cd3b9e7ad4a6d88853fbb52e56ef96b6519d0d))
