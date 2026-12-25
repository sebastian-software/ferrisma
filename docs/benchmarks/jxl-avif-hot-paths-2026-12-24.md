# JPEG XL and AVIF hot paths for photos

Less work per sample and per block in the decoders, the encoders and the color
transform. The output of every case is byte-identical to the base, which is
Ferrisma `66694c0d`.

| Part | Change |
| --- | --- |
| JPEG XL decoder | MA tree leaves from sets, a gradient loop without edge checks, both contexts of the next AC coefficient looked up early, runs of zero coefficients and zero IDCT columns skipped, planes from zeroed memory |
| JPEG XL encoder | AC strategy candidates end once they cannot win, half costs and sub-block DCTs are shared, a shorter chroma-from-luma search |
| dav1d | `decode_coefs` keeps the entropy decoder's state in registers over a block |
| libaom | Gradient bins without branches, a vectorized distortion with quantization matrices, the coefficient search ends at the best transform's cost |
| Engine | One pass over linear rows, a table for 8-bit codes in float rows |

libjxl-rs [ADR 0003](../../codecs/libjxl-rs/docs/adr/0003-rust-representation.md),
libavif-rs [ADR 0059](../../codecs/libavif-rs/docs/adr/0059-freeze-the-libaom-translation-and-gate-owned-code-on-golden-outputs.md)
and [ADR 0062](../../codecs/libavif-rs/docs/adr/0062-rebuild-dav1d-assembly-kernels-with-intrinsics.md),
and [ADR-0021](../adr/0021-working-precision-policy.md) describe the loops.

## M1 Ultra

`ferrisma` CLI with `lto = "fat"` and one codegen unit, builds interleaved. CPU
cycles in billions, the smallest of 7 runs, for the whole process, while other
jobs ran. The JPEG XL and AVIF inputs are a 12-megapixel version of the
24-megapixel photo that the JPEG cases read. One transform and one encoder
thread, except in the last three rows.

A copy of the base binary in the same run was within 1.1% in the cases with one
thread and within 2.1% in those with four.

| Case | Cycles before | After | Change | Instructions |
| --- | ---: | ---: | ---: | ---: |
| JPEG XL distance 1 → JPEG, 1600 px | 1.150 | 1.007 | −12.4% | −12.2% |
| JPEG XL distance 2, effort 5 → JPEG, 1600 px | 1.249 | 1.138 | −8.9% | −10.0% |
| JPEG XL lossless, effort 2 → JPEG, 1600 px | 2.192 | 1.839 | −16.1% | −15.4% |
| JPEG XL lossless, effort 7 → JPEG, 1600 px | 6.912 | 3.959 | −42.7% | −26.3% |
| AVIF 4:2:0, 8 bits → JPEG, 1600 px | 0.846 | 0.724 | −14.5% | −2.3% |
| AVIF 4:4:4, 10 bits → JPEG, 1600 px | 1.090 | 0.945 | −13.3% | −3.7% |
| JPEG → JPEG XL, 1600 px | 2.347 | 1.721 | −26.6% | −31.7% |
| JPEG → JPEG XL, 400 px | 0.564 | 0.525 | −7.0% | −11.7% |
| JPEG → JPEG XL lossless, 1600 px | 0.797 | 0.796 | −0.0% | −0.1% |
| JPEG → AVIF 4:2:0, 8 bits, 1600 px | 2.021 | 1.960 | −3.0% | −1.8% |
| JPEG → AVIF 4:4:4, 10 bits, 1600 px | 2.370 | 2.297 | −3.0% | −1.9% |
| JPEG → AVIF, 400 px | 0.559 | 0.558 | −0.2% | −0.5% |
| JPEG XL distance 1 → AVIF, 1600 px | 2.563 | 2.356 | −8.1% | −7.1% |
| AVIF 4:2:0 → JPEG XL, 1600 px | 2.634 | 1.868 | −29.1% | −30.9% |
| JPEG XL distance 1 → JPEG, 4 threads | 1.283 | 1.144 | −10.8% | −12.0% |
| JPEG → JPEG XL, 4 threads | 2.567 | 1.964 | −23.5% | −31.2% |
| JPEG → AVIF, 4 threads | 2.111 | 2.077 | −1.6% | −1.7% |

The 400 px AVIF and the lossless JPEG XL encodes do not gain, and the change of
the AVIF encode with four threads is within the noise.

Peak resident memory of the lossless JPEG XL decodes falls from 304 to 166 MiB
(effort 2) and from 302 to 165 MiB (effort 7), and of the lossy ones from 180 to
176 MiB. The other cases stay within 1 MiB, except JPEG XL → AVIF (178 to
172 MiB).

### Inputs and commands

The photo is `ferrisma-mountain.jpg` from the [corpus](corpus-and-comparison.md)
(SHA-256 `e1c73ee88188b350464d0b63599301c84585fc2ca0345416d84293f0fa5ba13b`).
The base binary made the 12-megapixel inputs, each command with
`4240 2832 --assume-srgb`, unless the table names CJXL:

| File | Made from | Options | SHA-256 |
| --- | --- | --- | --- |
| `m12.png` | the photo | `--fit=inside` | `04f29812a82306281e280218e3d5303a00393775e588537f25f53a4ac2d3ab6a` |
| `m12-d1.jxl` | `m12.png` | | `f36d9d0c3917debf739ee198365a3567c5274398bd44022691dda7f07caa1e32` |
| `m12-ll.jxl` | `m12.png` | `--jxl-lossless` | `957539214f355f6f5d6686efbe42a47a1c332c95b4717c3c31e60bf0d39f4b18` |
| `m12-420.avif` | `m12.png` | `--avif-quality=80 --avif-chroma=420` | `e6398d4f6e88bf5592631d86a1b25e974a302fbd93c2844003727e3a835d269c` |
| `m12-444-10.avif` | `m12.png` | `--avif-quality=80 --avif-chroma=444 --avif-depth=10` | `e2ea31196402cf47417b73c5b6b893896c2618e4bfdb53ce92addddaedb4d355` |
| `m12-ll-e7.jxl` | `m12.png` | CJXL: `-d 0 -e 7` | `b9cd23521d8b8a1672eb91842aa7515cc6093e36ef55b8ff6a2483677edcabe8` |
| `m12-d2-e5.jxl` | `m12.png` | CJXL: `-d 2 -e 5` | `c9671372a5da3a341ac76a7a15bcd95b7b0282b14055d50616e4ba59965b0e0c` |

```sh
CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 \
  cargo build --release --locked -p ferrisma --features cli --bin ferrisma

# "cycles elapsed" and "instructions retired" of each run
/usr/bin/time -l ferrisma INPUT OUTPUT 1600 1600 --fit=inside --assume-srgb \
  --transform-threads=1 --encoder-threads=1
```

The 400 px cases pass `400 400`, and the 10-bit AVIF cases add
`--avif-depth=10 --avif-chroma=444`. The output of every run was compared with
the base by SHA-256.

## Hosted runners

One run each on `ubuntu-24.04` (Xeon 6975P-C) and `ubuntu-24.04-arm`
(Neoverse-N2), for commit `89be54e2`. User and system CPU seconds of the whole
process, the median of 11 interleaved runs. A copy of the
base binary in the same run was within 0.9%, so changes below 1% say nothing.

The photo is `photo12` of `scripts/bench/ci-perf/make_masters.sh` (4032×3024),
encoded with `cjpeg -quality 92` for the JPEG cases. The base binary made the
JPEG XL and AVIF inputs with its default quality, except the effort 7 file, from
CJXL. Options and builds are those of the M1 runs.

| Case | Xeon before | After | Change | N2 before | After | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| JPEG XL distance 1 → JPEG, 1600 px | 0.451 | 0.401 | −11.2% | 0.535 | 0.503 | −5.9% |
| JPEG XL lossless, effort 2 → JPEG, 1600 px | 0.760 | 0.527 | −30.6% | 0.886 | 0.595 | −32.8% |
| JPEG XL lossless, effort 7 → JPEG, 1600 px | 2.640 | 2.209 | −16.3% | 2.739 | 2.169 | −20.8% |
| AVIF 4:2:0, 8 bits → JPEG, 1600 px | 0.251 | 0.243 | −3.0% | 0.332 | 0.320 | −3.8% |
| AVIF 4:4:4, 10 bits → JPEG, 1600 px | 0.354 | 0.312 | −11.9% | 0.442 | 0.427 | −3.3% |
| JPEG → JPEG XL, 1600 px | 0.749 | 0.514 | −31.3% | 1.243 | 0.786 | −36.8% |
| JPEG → JPEG XL, 400 px | 0.113 | 0.095 | −15.3% | 0.166 | 0.132 | −20.7% |
| JPEG → JPEG XL lossless, 1600 px | 0.234 | 0.232 | −0.8% | 0.262 | 0.263 | +0.1% |
| JPEG → AVIF 4:2:0, 8 bits, 1600 px | 0.786 | 0.754 | −4.2% | 0.887 | 0.883 | −0.5% |
| JPEG → AVIF 4:4:4, 10 bits, 1600 px | 1.004 | 0.972 | −3.2% | 1.132 | 1.129 | −0.2% |
| JPEG → AVIF, 400 px | 0.148 | 0.146 | −1.4% | 0.173 | 0.174 | +0.5% |
| JPEG XL distance 1 → AVIF, 1600 px | 1.116 | 1.037 | −7.1% | 1.279 | 1.240 | −3.0% |
| AVIF 4:2:0 → JPEG XL, 1600 px | 0.884 | 0.651 | −26.3% | 1.427 | 0.962 | −32.6% |
| JPEG XL distance 1 → JPEG, 4 threads | 0.688 | 0.634 | −7.9% | 0.570 | 0.533 | −6.3% |
| JPEG → JPEG XL, 4 threads | 1.248 | 0.872 | −30.1% | 1.324 | 0.862 | −34.9% |
| JPEG → AVIF, 4 threads | 1.229 | 1.185 | −3.6% | 0.917 | 0.914 | −0.3% |

On the N2 the AVIF encoder does not gain. An earlier run, before the review
fixes, had an EPYC 9V74 as its x86-64 machine. It gained less in most cases, for
example 4.1% instead of 11.2% in the first row, so the x86-64 column depends on
the processor.

## Tried and not kept

- A pool for the mode contexts of the libaom encoder: 1.2 to 1.7% fewer
  instructions for an AVIF encode, but it adds a field to a C record, and
  `check_aom_abi.py` requires the layout of the original.
- A pool for spare image planes in the JPEG XL decoder: not safe when several
  threads return planes.
- A vectorized search for the chromacity maxima in the JPEG XL encoder: within
  the noise.
