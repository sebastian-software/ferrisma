# Changelog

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
