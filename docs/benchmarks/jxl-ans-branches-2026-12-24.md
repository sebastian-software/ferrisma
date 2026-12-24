# JPEG XL entropy coding without unpredictable branches

The rANS state takes in or gives out 16 bits after some symbols. For which ones
can be difficult for a branch predictor to find. The port branched on it in both
directions.

- **Decoder** (`read_symbol_ans_without_refill` in `dec_ans.rs`): the refill is
  now a select, as in libjxl's source.
- **Encoder** (`put_symbol` and `write_tokens` in `enc_ans.rs`): the state's bits
  are now a select, and the extra bits and the state's bits of a token are added
  together. libjxl branches on both. The written bits do not change.

The base is Ferrisma `db69abea`.

## M1 Ultra

`ferrisma` CLI with one transform thread and `lto = "fat"`, builds interleaved.
CPU cycles in billions, the smallest of 5 runs (7 for the lossy encoder), while
other jobs ran. Decoding includes a resize and a fast PNG encode.

| Case | Before | After | Change |
| --- | ---: | ---: | ---: |
| Encode lossless, 2400 px | 1.331 | 1.263 | −5.1% |
| Encode lossy, 2400 px | 6.333 | 6.257 | −1.2% |
| Decode lossless, 2400 px | 1.123 | 1.071 | −4.7% |
| Decode lossy, 4000 px | 1.520 | 1.499 | −1.4% |

The lossy encoder's change is within the noise: a copy of the base binary
measured −0.9% in the same run. Peak resident memory is unchanged at 204 MiB
(lossless) and 274 MiB (lossy). All outputs are byte-identical.

## Hosted runners

Run [51480940640](https://github.com/sebastian-software/ferrisma/actions/runs/51480940640):
the same CLI cases with a 12-megapixel photo and 2400 px JPEG XL files. Median
CPU seconds of 11 interleaved runs. The outputs of the last run of each build
are byte-identical.

| Case | EPYC 9V45 | Change | Neoverse-V3 | Change |
| --- | ---: | ---: | ---: | ---: |
| Encode lossless | 0.516 → 0.507 | −1.8% | 0.486 → 0.474 | −2.5% |
| Encode lossy | 1.737 → 1.729 | −0.4% | 2.936 → 2.934 | −0.1% |
| Decode lossless | 0.267 → 0.252 | −5.4% | 0.326 → 0.312 | −4.3% |
| Decode lossy | 0.170 → 0.166 | −2.2% | 0.195 → 0.193 | −1.1% |
