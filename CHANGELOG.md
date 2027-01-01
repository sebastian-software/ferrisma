# Changelog

## [0.6.0](https://github.com/sebastian-software/ferrisma/compare/ferrisma-v0.5.0...ferrisma-v0.6.0) (2027-01-01)


### ⚠ BREAKING CHANGES

* **node:** transcodeBatch and runRecipeBatch resolve even if inputs fail. Check `failed` or `item.error` before you use an item.
* **dav1d:** drop multi-frame decoding and keep intra-frame threading ([#777](https://github.com/sebastian-software/ferrisma/issues/777))
* **avif:** ferrisma-libaom's C ABI exports (ferrisma_* symbols), public aom::raw module, and Cargo features c-abi, port-test-bridges, and port-macro-tests are removed in favor of the safe Rust API.

### Bug Fixes

* **aom:** dispatch aom_fdct4x4 SIMD kernels for highbd lossless parity ([#767](https://github.com/sebastian-software/ferrisma/issues/767)) ([23955a8](https://github.com/sebastian-software/ferrisma/commit/23955a826415b47d0650392e32dab2f441b09f18))
* **aom:** do not treat a frame of the minimum width as scaled by superres ([#865](https://github.com/sebastian-software/ferrisma/issues/865)) ([9c5ec99](https://github.com/sebastian-software/ferrisma/commit/9c5ec9934baa160aeda614a3e300b70fc5e4195e))
* **aom:** don't leak or crash after an out-of-memory error ([#873](https://github.com/sebastian-software/ferrisma/issues/873)) ([629792a](https://github.com/sebastian-software/ferrisma/commit/629792ad5ebe471b23c065c702a4108a430055b9)), closes [#863](https://github.com/sebastian-software/ferrisma/issues/863) [#864](https://github.com/sebastian-software/ferrisma/issues/864)
* **aom:** encode again after a size change or with unused tile groups ([#861](https://github.com/sebastian-software/ferrisma/issues/861)) ([32300a4](https://github.com/sebastian-software/ferrisma/commit/32300a417d5f49c60c17daf61d200cbbb0657b56))
* **aom:** give encoder threads at least 1 MiB of stack ([#862](https://github.com/sebastian-software/ferrisma/issues/862)) ([b47b085](https://github.com/sebastian-software/ferrisma/commit/b47b0853decd137409fe733e6905aef5d45efb4c)), closes [#743](https://github.com/sebastian-software/ferrisma/issues/743)
* **aom:** recover exposed provenance for HBD planes in yuvconfig2image ([#825](https://github.com/sebastian-software/ferrisma/issues/825)) ([ebce898](https://github.com/sebastian-software/ferrisma/commit/ebce898017449c8eebfe2f3526cc052bc118f08a)), closes [#743](https://github.com/sebastian-software/ferrisma/issues/743)
* **aom:** validate input changes with encoder lookahead ([#887](https://github.com/sebastian-software/ferrisma/issues/887)) ([4439532](https://github.com/sebastian-software/ferrisma/commit/44395321a71c12bd8b82de77b7b4066b0d724b7c))
* **metadata:** report XMP text outside properties as discarded ([#877](https://github.com/sebastian-software/ferrisma/issues/877)) ([07f32a5](https://github.com/sebastian-software/ferrisma/commit/07f32a5795233a3c50187a71390a5702213b1b5d))
* **node:** accept recipes with a single output format ([#874](https://github.com/sebastian-software/ferrisma/issues/874)) ([e5d1d9f](https://github.com/sebastian-software/ferrisma/commit/e5d1d9f6276bfdbe99692fc12eb6210bda4a98a6))
* **node:** return failed batch inputs per item ([#871](https://github.com/sebastian-software/ferrisma/issues/871)) ([2ff76ad](https://github.com/sebastian-software/ferrisma/commit/2ff76adbd7a49ed028894f2417a586602e210d75)), closes [#859](https://github.com/sebastian-software/ferrisma/issues/859)
* **png,metadata:** fuzz PNG input and the sanitizers, and fix two bugs ([#876](https://github.com/sebastian-software/ferrisma/issues/876)) ([e0238dd](https://github.com/sebastian-software/ferrisma/commit/e0238ddaf869c8a07fe7f75b5a2508c4b54f17ea))


### Code Refactoring

* **avif:** give libaom a Rust interface and remove its C interface ([#774](https://github.com/sebastian-software/ferrisma/issues/774)) ([887fa3f](https://github.com/sebastian-software/ferrisma/commit/887fa3f6406feed4ddb5e7414534a44db6545542))
* **dav1d:** drop multi-frame decoding and keep intra-frame threading ([#777](https://github.com/sebastian-software/ferrisma/issues/777)) ([bc34aa7](https://github.com/sebastian-software/ferrisma/commit/bc34aa7b7fa41573fd7955f0d42b3ae0718b1c4d))

## [0.5.0](https://github.com/sebastian-software/ferrisma/compare/ferrisma-v0.4.0...ferrisma-v0.5.0) (2026-12-29)


### ⚠ BREAKING CHANGES

* **avif:** the C interface of ferrisma-dav1d and its feature `c-abi` are removed, with own memory allocators, user data, the separate function for film grain, and the duration, offset and size of a packet.
* **avif:** ferrisma-libavif-sharpyuv has no further releases. A profile section for it in Cargo.toml can go.
* **avif:** `avif::safe::RwData` is removed. The encoder returns the file as a `Vec<u8>`.
* **avif:** convert between RGB and YUV in safe Rust ([#734](https://github.com/sebastian-software/ferrisma/issues/734))
* **avif:** remove gain maps, sample transforms and grid encoding ([#728](https://github.com/sebastian-software/ferrisma/issues/728))
* **avif:** the C functions and types of ferrisma-libavif and its `c-abi` feature are removed.
* **aom:** the Rust paths of the raw libaom items changed. Types are in `aom::types`, functions in modules such as `aom::av1::encoder::encoder`. `aom::raw` still holds the C API.
* **dav1d:** share the dav1d types and call its modules directly ([#704](https://github.com/sebastian-software/ferrisma/issues/704))
* **avif:** share the libavif types and call its modules directly ([#703](https://github.com/sebastian-software/ferrisma/issues/703))
* **avif:** ferrisma-libavif no longer has the features mini, extended-pixi, libgav1, rav1e, svt, libyuv, and avm. They were off by default; code that enables one of them no longer builds.

### Features

* **cargo:** enable all formats and icc by default (ADR-0018) ([#686](https://github.com/sebastian-software/ferrisma/issues/686)) ([2a8cd6a](https://github.com/sebastian-software/ferrisma/commit/2a8cd6a0d1b2122f5a8725ad71eba2f75bb26648))
* **node:** add typed responsive imports for Vite dev and build ([#750](https://github.com/sebastian-software/ferrisma/issues/750)) ([3c5ef5b](https://github.com/sebastian-software/ferrisma/commit/3c5ef5bd770e9fffa2caf2e9700afa46e6473784))
* **responsive:** plan and encode bounded upright image variants ([#748](https://github.com/sebastian-software/ferrisma/issues/748)) ([73a0684](https://github.com/sebastian-software/ferrisma/commit/73a0684e50340e4794fe5d4516dc5adfc5482f8f))
* **responsive:** reuse verified variants across independent builds ([#749](https://github.com/sebastian-software/ferrisma/issues/749)) ([20185d8](https://github.com/sebastian-software/ferrisma/commit/20185d8a9034d9bffdf28f13224269ee720a4168))
* **responsive:** select WebP method and quality per request ([#755](https://github.com/sebastian-software/ferrisma/issues/755)) ([4522524](https://github.com/sebastian-software/ferrisma/commit/452252403411d39b6a92ddc30b01f5669231f844))
* **vite:** bound responsive image imports by concurrency and memory budget ([#756](https://github.com/sebastian-software/ferrisma/issues/756)) ([ccce027](https://github.com/sebastian-software/ferrisma/commit/ccce027c3d84f33c6db879f6bfd3e12c4517153e))


### Bug Fixes

* **aom:** keep the chroma quantization matrix level inside its tables ([#717](https://github.com/sebastian-software/ferrisma/issues/717)) ([4b49e20](https://github.com/sebastian-software/ferrisma/commit/4b49e201811c896481b51573d79dd76c7539b7b4))
* **avif:** scale like the original libavif on x86-64, and test against it ([#726](https://github.com/sebastian-software/ferrisma/issues/726)) ([0cdddc2](https://github.com/sebastian-software/ferrisma/commit/0cdddc29c74249a7e3fe7180e0dca5113b2272e4))
* **avif:** support encoder sequence timestamps and remove oracle clock flakiness ([#760](https://github.com/sebastian-software/ferrisma/issues/760)) ([314924c](https://github.com/sebastian-software/ferrisma/commit/314924cc33740b7433b90179aca66473d9c300e4))
* **dav1d:** validate alignment before calling posix_memalign ([#762](https://github.com/sebastian-software/ferrisma/issues/762)) ([ccb6381](https://github.com/sebastian-software/ferrisma/commit/ccb63811de516a8f34d1a3b89d2c7b0c207ea3fe))
* **jxl:** accept PR [#698](https://github.com/sebastian-software/ferrisma/issues/698) and [#708](https://github.com/sebastian-software/ferrisma/issues/708) ANS changes in the ICC reader audit ([#761](https://github.com/sebastian-software/ferrisma/issues/761)) ([6bc42f7](https://github.com/sebastian-software/ferrisma/commit/6bc42f75239f02dd1f81e4e5a20c70cd6da6c808)), closes [#709](https://github.com/sebastian-software/ferrisma/issues/709)
* **release:** order ferrisma-libjpeg-turbo before ferrisma-jpeg-enc and enforce publish order ([#685](https://github.com/sebastian-software/ferrisma/issues/685)) ([2df633e](https://github.com/sebastian-software/ferrisma/commit/2df633e8b967f86ae6125f4ebfa028917aeb9f72))


### Performance Improvements

* **avif:** add bit-identical SIMD YUV-to-RGB kernels and 16-bit sRGB LUT ([#693](https://github.com/sebastian-software/ferrisma/issues/693)) ([054c339](https://github.com/sebastian-software/ferrisma/commit/054c3399c1bc216f63f2a0509edced3d3a6eb80c))
* faster JPEG XL and AVIF photo pipelines with the same output ([#708](https://github.com/sebastian-software/ferrisma/issues/708)) ([d49bfcf](https://github.com/sebastian-software/ferrisma/commit/d49bfcf2e9cd8c5718d028a570ed0ebbbb69a8a4))
* **jxl:** parallelize libjxl-rs encode/decode and add linear-sRGB XYB decode path ([#694](https://github.com/sebastian-software/ferrisma/issues/694)) ([db69abe](https://github.com/sebastian-software/ferrisma/commit/db69abead27ee54bda5abbc940035609a1e9a5a0))
* **jxl:** remove hard-to-predict branches from entropy coding ([#698](https://github.com/sebastian-software/ferrisma/issues/698)) ([38925d1](https://github.com/sebastian-software/ferrisma/commit/38925d1657c60f1525b387c18e82b8d0ec2edebc))
* **resize:** speed up the row stages around the resampler ([#697](https://github.com/sebastian-software/ferrisma/issues/697)) ([d36882d](https://github.com/sebastian-software/ferrisma/commit/d36882d8fd714e80ee1243571265f940a987647b))
* **webp:** count intra4 AC levels with SSE2 and NEON ([#758](https://github.com/sebastian-software/ferrisma/issues/758)) ([3164aec](https://github.com/sebastian-software/ferrisma/commit/3164aecaee7ad4c6aefa3c177d60e51ae8927c3f))
* **webp:** speed up the lossy encoder on NEON and SSE2 ([#695](https://github.com/sebastian-software/ferrisma/issues/695)) ([c29b13f](https://github.com/sebastian-software/ferrisma/commit/c29b13f5007bd783ee3ab71fa6b324dce5a951d7))


### Code Refactoring

* **aom:** share the libaom types and call its modules directly ([#705](https://github.com/sebastian-software/ferrisma/issues/705)) ([e51ed7c](https://github.com/sebastian-software/ferrisma/commit/e51ed7c00f655d2df0135823463f6d9cc0a94dbf))
* **avif:** convert between RGB and YUV in safe Rust ([#734](https://github.com/sebastian-software/ferrisma/issues/734)) ([bb3b98f](https://github.com/sebastian-software/ferrisma/commit/bb3b98f665d8ac224d2ea01ebc067cc76b0b725a))
* **avif:** give dav1d a Rust interface and remove its C interface ([#742](https://github.com/sebastian-software/ferrisma/issues/742)) ([b67f028](https://github.com/sebastian-software/ferrisma/commit/b67f028b6643b5c2a74b3d26f696c716e8397b3e))
* **avif:** make the encoder and the codecs Rust types ([#738](https://github.com/sebastian-software/ferrisma/issues/738)) ([1e75de4](https://github.com/sebastian-software/ferrisma/commit/1e75de4c52b9d2676cae8f241f2e34ba00af1978))
* **avif:** remove gain maps, sample transforms and grid encoding ([#728](https://github.com/sebastian-software/ferrisma/issues/728)) ([49ee715](https://github.com/sebastian-software/ferrisma/commit/49ee71547a14078882aec6cd554c589b3c3aeda2))
* **avif:** remove the C interface of libavif ([#727](https://github.com/sebastian-software/ferrisma/issues/727)) ([e35b964](https://github.com/sebastian-software/ferrisma/commit/e35b9643334b348af0c77c2f3c58c8d1b584a3cc))
* **avif:** remove the seven optional libavif configurations ([#702](https://github.com/sebastian-software/ferrisma/issues/702)) ([1c2a437](https://github.com/sebastian-software/ferrisma/commit/1c2a4377308ca883e9a22179a901ec9e3fc5b1ea))
* **avif:** share the libavif types and call its modules directly ([#703](https://github.com/sebastian-software/ferrisma/issues/703)) ([60f309e](https://github.com/sebastian-software/ferrisma/commit/60f309e574617fa7967d26bf738d4ceac72e83c7))
* **avif:** use the shared SharpYUV core and remove the C package ([#740](https://github.com/sebastian-software/ferrisma/issues/740)) ([a97e5e4](https://github.com/sebastian-software/ferrisma/commit/a97e5e48f618ddf36f69c86057dab34487825238))
* **dav1d:** share the dav1d types and call its modules directly ([#704](https://github.com/sebastian-software/ferrisma/issues/704)) ([4ec3b86](https://github.com/sebastian-software/ferrisma/commit/4ec3b86b025ecfcbdf17f504d3ced88bcac9ba1b))

## [0.4.0](https://github.com/sebastian-software/ferrisma/compare/ferrisma-v0.3.0...ferrisma-v0.4.0) (2026-12-22)


### Features

* **bench,node:** add Ferrisma vs. Sharp batch benchmark suite and experimental Node.js N-API binding ([#663](https://github.com/sebastian-software/ferrisma/issues/663)) ([ea371d9](https://github.com/sebastian-software/ferrisma/commit/ea371d9fe0ba0900cb84799343e4fc08aa3c1526))
* **jpeg:** add opt-in jpeg-write output via Ferrisma-owned ferrisma-jpeg-enc ([#679](https://github.com/sebastian-software/ferrisma/issues/679)) ([3caef9d](https://github.com/sebastian-software/ferrisma/commit/3caef9d2d6ef0b21d3fe7a4dae05447468e002a5))
* **kernels:** enable AVX-512 by default on x86-64 and record [#245](https://github.com/sebastian-software/ferrisma/issues/245) SIMD evaluation ([#677](https://github.com/sebastian-software/ferrisma/issues/677)) ([adca61a](https://github.com/sebastian-software/ferrisma/commit/adca61ac02aa58be8080110081701eef40fa162c))
* **metadata:** add opt-in selective metadata preservation (EXIF / XMP / IPTC) ([#676](https://github.com/sebastian-software/ferrisma/issues/676)) ([2c9cf23](https://github.com/sebastian-software/ferrisma/commit/2c9cf2347cdb878f8f4445584fe6106eb3f97eee))
* **pipeline:** add flip, flop, and 90-degree rotate transforms (ADR-0055) ([#684](https://github.com/sebastian-software/ferrisma/issues/684)) ([d57b567](https://github.com/sebastian-software/ferrisma/commit/d57b567e41b2eed25b903ee98df64b59a23d975d))
* **pipeline:** add opt-in alpha flattening (ADR-0054) ([#683](https://github.com/sebastian-software/ferrisma/issues/683)) ([e4ac949](https://github.com/sebastian-software/ferrisma/commit/e4ac949daa335d9f534c6016e40b37ecd26cba74))
* **pipeline:** add opt-in canvas extend padding (ADR-0056) ([#682](https://github.com/sebastian-software/ferrisma/issues/682)) ([ff06732](https://github.com/sebastian-software/ferrisma/commit/ff067326b4ce1cb900543033a7f2e2804473f0d8))
* **pipeline:** add opt-in image compositing (ADR-0057) ([#681](https://github.com/sebastian-software/ferrisma/issues/681)) ([cfa0a7b](https://github.com/sebastian-software/ferrisma/commit/cfa0a7b3223dc4533e2ffc14e4038dbf37648437))
* **pipeline:** add opt-in post-downscale sharpening (unsharp mask) ([#675](https://github.com/sebastian-software/ferrisma/issues/675)) ([899309c](https://github.com/sebastian-software/ferrisma/commit/899309c00b9c4d5e97f778e8fa889b2f37a1acbe))
* **png:** add Ferrisma-owned ferrisma-png crate and png-read/png-write support ([#672](https://github.com/sebastian-software/ferrisma/issues/672)) ([89bf6ff](https://github.com/sebastian-software/ferrisma/commit/89bf6ffdefbf4c44156e57d5aaf267ab63226579))
* **recipe,bench:** add Engine::run_batch multi-recipe scheduler and WebP quality matching ([#671](https://github.com/sebastian-software/ferrisma/issues/671)) ([59ba55e](https://github.com/sebastian-software/ferrisma/commit/59ba55e53032feaab2a3fd40b0b47311ba004b85))
* **recipe:** calibrate JPEG Quality tiers and densities with SSIMULACRA 2 ([#680](https://github.com/sebastian-software/ferrisma/issues/680)) ([b03dc8d](https://github.com/sebastian-software/ferrisma/commit/b03dc8de82a79b20d3f1b9af72c747aa5f5bae55))


### Bug Fixes

* **ci:** harden ITU T.83 fetch with retries and single cache-priming job ([#678](https://github.com/sebastian-software/ferrisma/issues/678)) ([72bf456](https://github.com/sebastian-software/ferrisma/commit/72bf45665c90b1dbcda4737930d9025e7e7b29e2))


### Performance Improvements

* **pipeline:** streamline lossy WebP intake/framing and add LPT batch scheduling ([#668](https://github.com/sebastian-software/ferrisma/issues/668)) ([2cd6be8](https://github.com/sebastian-software/ferrisma/commit/2cd6be8af2977aa1d9e527b459856d457a86960d))

## [0.3.0](https://github.com/sebastian-software/ferrisma/compare/ferrisma-v0.2.0...ferrisma-v0.3.0) (2026-12-20)


### Features

* **aom:** add Windows MSVC shims, LLP64 fixes, and Windows CI tests ([#642](https://github.com/sebastian-software/ferrisma/issues/642)) ([3fce21f](https://github.com/sebastian-software/ferrisma/commit/3fce21f78ad5ff53744527c9c73d529e9b994b04))
* **avif:** add opt-in chroma-aware native AVIF YUV pipeline ([#57](https://github.com/sebastian-software/ferrisma/issues/57)) ([#389](https://github.com/sebastian-software/ferrisma/issues/389)) ([0867b00](https://github.com/sebastian-software/ferrisma/commit/0867b00f04a6154b585e568dc1f5c3e09510598c))
* **avif:** add safe Rust API with explicit allocation and callback ownership ([#383](https://github.com/sebastian-software/ferrisma/issues/383)) ([48bcdba](https://github.com/sebastian-software/ferrisma/commit/48bcdba694cd3f3d1fd6d3297f608bd8be42af38))
* **avif:** add Windows MSVC shims for sharpyuv, dav1d, and libavif ([#641](https://github.com/sebastian-software/ferrisma/issues/641)) ([1f884f9](https://github.com/sebastian-software/ferrisma/commit/1f884f9a31680676ac46cd8e8aa9a2c4e17d2ea9))
* **avif:** enable GNU Linux ARM64 and Linux musl targets ([#639](https://github.com/sebastian-software/ferrisma/issues/639)) ([eb12bde](https://github.com/sebastian-software/ferrisma/commit/eb12bde645da14ad532662513d3ccd695d01d12f))
* **avif:** enable Windows x86-64 MSVC across libavif, CLI, CI, and docs ([#650](https://github.com/sebastian-software/ferrisma/issues/650)) ([497f9ea](https://github.com/sebastian-software/ferrisma/commit/497f9ea54d6248e2c99eb0b8470cff69e4c9b556))
* **avif:** validate AOM encode-only and decode-only configurations ([#390](https://github.com/sebastian-software/ferrisma/issues/390)) ([c8dc26e](https://github.com/sebastian-software/ferrisma/commit/c8dc26ec68eb34bebdfae1fdd01bc52b478a5b1d))
* **hdr:** add opt-in PQ and HLG tone mapping and reference white ([#28](https://github.com/sebastian-software/ferrisma/issues/28)) ([#395](https://github.com/sebastian-software/ferrisma/issues/395)) ([d45d6d6](https://github.com/sebastian-software/ferrisma/commit/d45d6d669cfa6122a1065cb308a21288a34f7ae0))
* **hdr:** add PQ/HLG HDR pass-through, HLG reference mode, and HDR metadata reporting ([#437](https://github.com/sebastian-software/ferrisma/issues/437)) ([45a0f51](https://github.com/sebastian-software/ferrisma/commit/45a0f510dfa6751b909ac9ffe811c09cd5fd4355)), closes [#28](https://github.com/sebastian-software/ferrisma/issues/28)
* **homepage:** show how one Rust recipe produces six responsive images ([#601](https://github.com/sebastian-software/ferrisma/issues/601)) ([bea2096](https://github.com/sebastian-software/ferrisma/commit/bea20968b059ff72821b20203b91b553d6d05a55))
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
* **simd:** add ferrisma-simd crate and adopt in JPEG and WebP ports ([#621](https://github.com/sebastian-software/ferrisma/issues/621)) ([791eac9](https://github.com/sebastian-software/ferrisma/commit/791eac908453969cdcf8195029350b699448f5b4))


### Bug Fixes

* **avif:** align Wiener test kernels for MSan and raise dav1d fuzz timeout ([#606](https://github.com/sebastian-software/ferrisma/issues/606)) ([cedc0cd](https://github.com/sebastian-software/ferrisma/commit/cedc0cd562be4fdff14628819c3084b5a44f4982))
* **avif:** declare ABI probe prototypes and split dav1d fuzz smoke jobs ([#428](https://github.com/sebastian-software/ferrisma/issues/428)) ([314bccd](https://github.com/sebastian-software/ferrisma/commit/314bccd1be2f7ebf71f9e04db79ed1c6cfa7571d))
* **avif:** enforce max_input_pixels on alpha items and AV1 frame-size overrides ([#535](https://github.com/sebastian-software/ferrisma/issues/535)) ([b192e6d](https://github.com/sebastian-software/ferrisma/commit/b192e6d931edfa899a86834bb907d846c5d35cf4))
* **avif:** fail closed on unconfirmed AOM golden outputs and restore PR C check ([#561](https://github.com/sebastian-software/ferrisma/issues/561)) ([092d021](https://github.com/sebastian-software/ferrisma/commit/092d02121b1efa267986d0094d7c10c5da0024e7))
* **avif:** parse demangled GNU ld --cref symbols in Linux ASan check ([#427](https://github.com/sebastian-software/ferrisma/issues/427)) ([7291428](https://github.com/sebastian-software/ferrisma/commit/7291428a94f96d4930358912fe969d20242236a3))
* **avif:** remove dead Darwin libc structs breaking Linux ABI probes ([#651](https://github.com/sebastian-software/ferrisma/issues/651)) ([624cd7b](https://github.com/sebastian-software/ferrisma/commit/624cd7bb5f9b4258de70f3aa44ebf840c5b34960))
* **avif:** resolve deep ABI, debug fault-sweep, macOS ASan, dav1d fuzz, and MSan blockers ([#657](https://github.com/sebastian-software/ferrisma/issues/657)) ([1324b23](https://github.com/sebastian-software/ferrisma/commit/1324b239afd3d76e4e75f872779b13b83e82e282))
* **ci:** raise deep fuzz RSS/replay budgets and allow mt-inter bitstream-pack error parity ([#658](https://github.com/sebastian-software/ferrisma/issues/658)) ([8cff66b](https://github.com/sebastian-software/ferrisma/commit/8cff66b0c7e56262a5d80cebc27bc47a4f362f31))
* **ci:** repair AVIF nightly tooling, failure reporter, and legacy JXL report job ([#603](https://github.com/sebastian-software/ferrisma/issues/603)) ([90ecf49](https://github.com/sebastian-software/ferrisma/commit/90ecf49d89a28d65a541805ff4e41e75185612b5))
* **cms:** validate ICC profile class and PCS and upgrade moxcms to 0.9.2 ([#446](https://github.com/sebastian-software/ferrisma/issues/446)) ([c2ca60a](https://github.com/sebastian-software/ferrisma/commit/c2ca60a0cbb9ca07a6c534d07ea0749f757fc1f7)), closes [#13](https://github.com/sebastian-software/ferrisma/issues/13)
* **codecs:** report codec allocation and thread-spawn failures as ResourceExhausted ([#558](https://github.com/sebastian-software/ferrisma/issues/558)) ([c2d5fe3](https://github.com/sebastian-software/ferrisma/commit/c2d5fe3873b9032d732e867140d044438a7435e9))
* **color:** align hidden-color scope, WebP metadata/ICC caps, monochrome AVIF, and native YUV CICP ([#611](https://github.com/sebastian-software/ferrisma/issues/611)) ([346d550](https://github.com/sebastian-software/ferrisma/commit/346d550d4904f241f34202d8c7f94dca9773860c))
* **dav1d:** read lf.level byte-by-byte in SIMD loopfilters to avoid 4:2:0 race ([#574](https://github.com/sebastian-software/ferrisma/issues/574)) ([d156cc4](https://github.com/sebastian-software/ferrisma/commit/d156cc45804e0ab80ed2d8f277bbe57c08e6829e)), closes [#573](https://github.com/sebastian-software/ferrisma/issues/573)
* **jpeg:** avoid re-entrant take_source_methods panic in resync_to_restart ([#655](https://github.com/sebastian-software/ferrisma/issues/655)) ([fa275e5](https://github.com/sebastian-software/ferrisma/commit/fa275e5b602b00fed36f83a51d6fa15c4b4fb070))
* **jpeg:** make ferrisma-libjpeg-turbo LLP64-clean and add Windows MSVC CI ([#640](https://github.com/sebastian-software/ferrisma/issues/640)) ([9c62205](https://github.com/sebastian-software/ferrisma/commit/9c622058866220588d0917243beb5f6989da1236))
* **jpeg:** share FastMcuPlan in pipelined decode for warning parity ([#605](https://github.com/sebastian-software/ferrisma/issues/605)) ([6c151d0](https://github.com/sebastian-software/ferrisma/commit/6c151d0e66ceaae4e48a0f068c0ddbb1e2b9f0bc))
* **jxl:** align C ABI skcms features and fix parity, UBSan, and Miri failures ([#604](https://github.com/sebastian-software/ferrisma/issues/604)) ([ef65925](https://github.com/sebastian-software/ferrisma/commit/ef65925e9ae4835d9531a98e4a730b61aa5f81fa))
* **jxl:** enforce per-frame pixel, layer count, and codec memory limits ([#488](https://github.com/sebastian-software/ferrisma/issues/488)) ([#555](https://github.com/sebastian-software/ferrisma/issues/555)) ([aa874b1](https://github.com/sebastian-software/ferrisma/commit/aa874b16b99d54ea80c9599e2e229340b1a283fe))
* **jxl:** resolve Miri provenance and Stacked Borrows findings in brotli and test helpers ([#381](https://github.com/sebastian-software/ferrisma/issues/381)) ([7c831d8](https://github.com/sebastian-software/ferrisma/commit/7c831d8c8f885e953493d93088a146be78a46e48)), closes [#94](https://github.com/sebastian-software/ferrisma/issues/94)
* **jxl:** resolve nightly audit, testdata, allocator order, and ubsan parity failures ([#483](https://github.com/sebastian-software/ferrisma/issues/483)) ([53c2ba7](https://github.com/sebastian-software/ferrisma/commit/53c2ba759d7a6b3438aeb5bd8067bcd0ca42ead7))
* **jxl:** support Linux ARM64 NEON dispatch and scope enc_fast_lossless UBSan ignorelist ([#430](https://github.com/sebastian-software/ferrisma/issues/430)) ([5b11dcb](https://github.com/sebastian-software/ferrisma/commit/5b11dcbef9aeb2ceac9b3df7b3b69abb29e0814f))
* **jxl:** synchronize chunked input test Source and normalize parallel callback order ([#656](https://github.com/sebastian-software/ferrisma/issues/656)) ([7281051](https://github.com/sebastian-software/ferrisma/commit/7281051f98ec61c5a26f56aa35c9c9b031bddf37))
* **libavif:** guard Decoder::reset and clear stale parsed state on IO changes ([#534](https://github.com/sebastian-software/ferrisma/issues/534)) ([42d2284](https://github.com/sebastian-software/ferrisma/commit/42d228448d80d929ada4c9f1716d77ba6f458237))
* **libjxl:** enable 32-bit compilation and ILP32 C ABI layout assertions ([#455](https://github.com/sebastian-software/ferrisma/issues/455)) ([7928297](https://github.com/sebastian-software/ferrisma/commit/7928297a62ade42d4117901118cf7f11ae3809f7)), closes [#453](https://github.com/sebastian-software/ferrisma/issues/453)
* **libjxl:** enforce release bounds checks in fast-lossless SIMD and adapter APIs ([#538](https://github.com/sebastian-software/ferrisma/issues/538)) ([a283c4b](https://github.com/sebastian-software/ferrisma/commit/a283c4b2a52202868e0b4302461191fe8f64a3ce))
* **pipeline:** gate native_yuv and feature-specific helpers for docs.rs clippy ([#509](https://github.com/sebastian-software/ferrisma/issues/509)) ([#557](https://github.com/sebastian-software/ferrisma/issues/557)) ([b0cb6b0](https://github.com/sebastian-software/ferrisma/commit/b0cb6b001a0ce513f1ab49992e4d5bd8b808c2c5))
* **pipeline:** resolve CLI limit, run_into staging, invariant kind, and YUV reason bugs ([#610](https://github.com/sebastian-software/ferrisma/issues/610)) ([994d0e6](https://github.com/sebastian-software/ferrisma/commit/994d0e6906be4e30281815014c524b6e8dc1cadf))
* **pipeline:** unblock and propagate worker panics as Internal ([#490](https://github.com/sebastian-software/ferrisma/issues/490)) ([#556](https://github.com/sebastian-software/ferrisma/issues/556)) ([5e20dd3](https://github.com/sebastian-software/ferrisma/commit/5e20dd33dfd7eecb156dc9446117e5d9bd218ed0))
* **recipe:** clamp XMP focus slice caps to UTF-8 char boundaries ([#554](https://github.com/sebastian-software/ferrisma/issues/554)) ([5ca6436](https://github.com/sebastian-software/ferrisma/commit/5ca6436c7f7b6af7dda10d523c49e2f782529bf2)), closes [#489](https://github.com/sebastian-software/ferrisma/issues/489)
* **recipe:** preserve target order and multiplicity in Recipe::hash ([#607](https://github.com/sebastian-software/ferrisma/issues/607)) ([eb64ae8](https://github.com/sebastian-software/ferrisma/commit/eb64ae8615808820f7be66f998356a1df0df774c))
* **recipe:** refuse no-op recipe settings in validation (ADR-0042) ([#559](https://github.com/sebastian-software/ferrisma/issues/559)) ([e3d01d0](https://github.com/sebastian-software/ferrisma/commit/e3d01d00b31b9b45954fb283709820a74217b778))
* **recipe:** report recipe I/O failures as ProcessingErrorKind::Io with source ([#560](https://github.com/sebastian-software/ferrisma/issues/560)) ([7128d0f](https://github.com/sebastian-software/ferrisma/commit/7128d0f47e7a858419243551b83efae6c6736151)), closes [#494](https://github.com/sebastian-software/ferrisma/issues/494)
* **webp:** match upstream x86 SIMD lossless_enc tail behavior in observation 496 ([#482](https://github.com/sebastian-software/ferrisma/issues/482)) ([b03b084](https://github.com/sebastian-software/ferrisma/commit/b03b0842e13a6a163dfaeabb6400f23b64220be4)), closes [#463](https://github.com/sebastian-software/ferrisma/issues/463) [#464](https://github.com/sebastian-software/ferrisma/issues/464) [#465](https://github.com/sebastian-software/ferrisma/issues/465)
* **xtask:** accept dash-prefixed values for partition run --label ([#635](https://github.com/sebastian-software/ferrisma/issues/635)) ([d5e0635](https://github.com/sebastian-software/ferrisma/commit/d5e0635c8af6d263552646de5846f32d4916c7fd))


### Performance Improvements

* **aom:** reduce translation overheads from bitfields and zero-init locals ([#380](https://github.com/sebastian-software/ferrisma/issues/380)) ([15c75ed](https://github.com/sebastian-software/ferrisma/commit/15c75edf06474e8fe38ea21ad2377dbf9bd5f2d0)), closes [#121](https://github.com/sebastian-software/ferrisma/issues/121)
* **avif:** accelerate ferrisma-libaom qmatrix quantization and Sobel HOG paths ([#654](https://github.com/sebastian-software/ferrisma/issues/654)) ([6a46afc](https://github.com/sebastian-software/ferrisma/commit/6a46afcc34d16914aa1148eafe4624f2c7d98365))
* **avif:** measure libavif RGB&lt;-&gt;YUV and add bit-identical SIMD RGB-&gt;YUV kernels ([#626](https://github.com/sebastian-software/ferrisma/issues/626)) ([#652](https://github.com/sebastian-software/ferrisma/issues/652)) ([75aa224](https://github.com/sebastian-software/ferrisma/commit/75aa224bdc0f74d1574f90217c9d68396bd227a6))
* **bench:** add Butteraugli opinion, non-sRGB ICC checks, and 2026-12-09 quality corpus record ([#424](https://github.com/sebastian-software/ferrisma/issues/424)) ([a062acb](https://github.com/sebastian-software/ferrisma/commit/a062acb4fb907cb62660dfd5665553585022dd68))
* **bench:** record 2026-12-08 three-column comparison and fix script flags ([#404](https://github.com/sebastian-software/ferrisma/issues/404)) ([d4fb918](https://github.com/sebastian-software/ferrisma/commit/d4fb918d3ffd62ec14175efa56f1bb9bff07b313))
* **decoders:** measure stage costs and managed vs opaque RSS boundaries ([#422](https://github.com/sebastian-software/ferrisma/issues/422)) ([e377cb1](https://github.com/sebastian-software/ferrisma/commit/e377cb18dc24445aa95d2e7ef0c31558050ae60d))
* **engine:** avoid sink zero-fill, document JPEG thread envelope, and silence audited AVIF warnings ([#614](https://github.com/sebastian-software/ferrisma/issues/614)) ([05d1a9b](https://github.com/sebastian-software/ferrisma/commit/05d1a9b147d8de972d8f9eda23bcb03f5b4046c5))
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
