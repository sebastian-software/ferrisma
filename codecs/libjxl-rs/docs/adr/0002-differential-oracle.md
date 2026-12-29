# Compare against the original C++ implementation

- Status: accepted (superseded in part by engine ADR-0041, 2026-11-13)
- Created: 2026-10-31
- Updated: 2026-12-17 (Cargo-built integration tests share `ferrisma-testkit` line-oracle runner, issue #551; before: 2026-12-08, `enc_fast_lossless` scalar/SIMD reference contract, issue #111)

> **2026-11-13: superseded in part by engine [ADR-0041](../../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md).** NaN payload bits are no longer part of the comparison: every finite word, infinity and signed zero stays bit-identical, a NaN must meet a NaN, and two NaNs compare equal whatever their sign and payload, except where the original only copies data (for example lossless float samples), where NaNs stay bit-exact. The competing-NaN-operand rules below (out-of-line accumulator-first additions, `-O0` observation units chosen to pin NaN payloads) are no longer required for the gate; the oracle's comparison changes accordingly. The oracle also gains a second half: a SIMD build of libjxl at the v1.0 level (NEON; AVX2 and the lower x86 levels) compared with the port's SIMD paths (#96), on AArch64 and on x86-64. Inputs that contain NaN or infinity follow ADR-0041's open question O1 (working rule pending owner confirmation). The mechanics change in separate work; the history below is unchanged.

> **2026-11-10 amendment:** [Ferrisma ADR-0027](../../../../docs/adr/0027-tiered-validation-and-rust-test-orchestration.md) supersedes the ordinary PR C++ oracle and full local macOS check on every ported-code change. The rationale and evidence below remain historical; deep validation and platform acceptance still apply under that decision.

Round trips within the Rust port can agree with each other while both differ
from libjxl. Tests therefore compile the pinned, unmodified C++ source into a
separate oracle executable and compare its observations with Rust.

The oracle's line protocol is test infrastructure. It calls original upstream
functions; it does not reimplement their algorithms. The Rust crate has no
C/C++ build or link dependency. `cpp-oracle` enables differential integration
tests and fails when the executable is unavailable. The repository check
command always runs this evidence.

Run the differential tests in the `checked` Cargo profile: release
optimizations with overflow checks and debug assertions enabled. Optimized code
keeps the long corpus fast, and the checks still catch an omitted wrapping
operation or a violated debug assertion. Plain release only removes those
checks, so it is compiled but not tested again, except for test files with a
`cfg(not(debug_assertions))` variant. The minimum Rust version is a compile
check of all targets. One pass runs against each oracle graph: the ordinary
graph is the reference behavior, and the ASan/UBSan graph detects undefined
behavior in the original per case. The audits keep proving that both graphs
give identical results for defined cases.

Native Linux and macOS CI remains the acceptance gate, in two tiers. A fast
tier runs for every pull request and on `main`: the static checks and the
ordinary Linux oracle in parallel partitions, reusing an oracle build cached
under its exact inputs. It is the required check before a change lands. The deep
tier runs both oracle graphs and every audit in parallel jobs, building each
oracle from source. It runs nightly on `main` on Linux and macOS, and on demand
on Linux (macOS only when the run sets `macos`), so a regression that only the
instrumented graph, macOS, or an audit detects can reach `main` for up to a day.
A failed nightly run opens or updates an issue, and the fix lands forward. Start
the deep tier on a branch before merging a change that touches an oracle, a
sanitizer, or audit inputs.

Until the first release, hosted macOS jobs do not gate pull requests. The
organization shares few hosted macOS runners, and a deep gate waited about 40
minutes per macOS job while its Linux jobs started at once; both defects the
deep gate found on 2026-11-05 were Linux-only. Development happens on macOS
ARM64, so a change that touches ported code lands only after the full local
`python3 tools/check.py` passes on macOS — with `--sanitizers` when it touches
an oracle, a sanitizer setting, or audit inputs — and the pull request records
the command and its result. A local run is not hosted evidence: the nightly
deep gate supplies that, and a release or an acceptance claim for macOS needs a
complete hosted macOS deep gate on the exact revision. Revisit this when macOS
runners stop being scarce or before the first release.

Compare encoded bytes and bit counts, decoded values, exact status codes,
consumed-bit counters, padding, truncation, and finalization behavior. Include
boundary values and deterministic generated inputs. Image-level conformance,
cross-platform behavior, and performance remain separate, future gates.

Build the complete original static codec library through its own CMake project,
with scalar Highway, Brotli, and skcms at upstream's submodule pins. This keeps
the reference's image entry points available without copying build definitions
or supplying replacement implementations. Disable upstream tools, tests, and
optional integrations; do not change codec routines. Generate export and version
headers through the original build. These dependencies belong exclusively to
the C++ oracle; normal Rust builds remain independent of them. Sanitizer flags
apply before adding the upstream project, covering the adapters, codec, and
built dependencies.

This requires a C++ toolchain and the reference's pinned dependencies for
the checks. Review the oracle whenever a source revision, compile configuration,
protocol, or ported boundary changes. Never turn missing oracle evidence into a
passing test.

Upstream test inventories run as differential histories on the inputs their
own pinned helpers build. Helpers such as CreateTestJXLCodestream,
GetTestHeader, AnalyzeCodestream, GetSomeTestImage and test::EncodeFile are
extracted verbatim and hash checked, without gtest: an adapter supplies
expectations that throw, the pinned testdata bytes instead of file readers, and
a genuine cjpeg file where a helper would call the extras libjpeg encoder,
which the oracle does not build. A check that compares output with the encoder
input (Butteraugli, pixel distances) is replaced by exact equality with the
original decoder's output, not by a tolerance. A history that sets a parallel
runner runs on both decoders with the same runner and thread count: the
original's thread or resizable runner, and its Rust translation. Which thread
runs which task, and in which order, is nondeterministic. These histories
therefore compare statuses, events, getters and outputs through caller
buffers, including callback output written into a caller buffer at its stride.
For these histories, the original with a runner must also reproduce its own
runner-free history exactly. That history compares every callback call in
order as well. The multithreaded callback's init arguments depend on the
runner and its thread count, not on the schedule. They compare for explicit
thread counts, together with a check that each run call's thread id is below
the latest init's count. Default thread counts follow the host's reported
concurrency, which Rust and libc++ may report differently, so histories that
observe thread counts set them explicitly. The runners themselves are tested
for the properties of `thread_parallel_runner_test.cc`, not for one schedule.

Public encoder histories compare the same way. The oracle unit
`encoder_public.cc` replays a caller history on the original public encoder
API and records every status, GetError value and output chunk, and the Rust
driver mirrors it token for token. Its stored-state checkpoint reads the
original encoder, frame settings and queued inputs with
`-fno-access-control` and serializes the stored metadata through the original
WriteCodestreamHeaders on a copy. While the encoder returns admission results
(ADR 0001), the same history also runs as a probe on the original that reports
its internal state at each AddImageFrame and ProcessOutput. A Rust admission
result must coincide with the original queueing a fast-lossless frame or
calling ProcessOneEnqueuedInput at that call; its history compares exactly up
to that call and is reported separately from exact parity. Encoder histories
pass C enum arguments only within the value range of their enumeration, since
other values are undefined in the original and abort its instrumented graph.
Float and float16 caller samples are finite and small at any offset and byte
order, so that the original's float-to-integer conversions stay defined.

<!-- encoder streaming -->
Encoder step 2 (2026-11-15) extends these histories with the caller
callbacks of JxlEncoderSetOutputProcessor and JxlEncoderAddChunkedFrame. Both
drivers implement the same recording output processor (buffer schedules,
seek support, stop requests) and recording chunked input source (row
padding, failing requests) in `tools/oracle/encoder_streaming.h` and
`tests/support/encoder_public.rs`; every callback the encoder makes is logged
in order with its arguments, and the log, the written file and the statuses
are compared exactly. The log uses a lossless run-length notation, so that
byte-sized buffers stay comparable. Wrapper histories in which a buffer's
release fails inside its destructor trip a debug-only assertion the release
reference compiles out; the checked profile counts and leaves them out.
<!-- end encoder streaming -->

<!-- encoder container -->
Encoder step 3 (2026-11-15) adds three kinds of observation. The `ectr-*`
requests of `encoder_container.cc` call the original's WriteBoxHeader,
AppendBoxHeader and MakeContainerHeader directly, because the public
histories cannot reach a 64-bit box size (a 4 GiB box or codestream) and the
encoder never writes an unbounded box. The `P` operation of both encoder
drivers replays encode_test's ProcessEncoder loop on one caller buffer that
persists across calls and doubles on NEED_MORE_OUTPUT, so the upstream
container cases run with their own output schedule. Box contents (`O`) and
pixels (`a`) may be given in hex; the upstream cases take their pixels from
the original's GetSomeTestImage (`ectr-pixels`), which both drivers then
pass to their encoder.
<!-- end encoder container -->

The encoder transform unit `encoder_transforms.cc` calls the archive's own
Symmetric5, SlowSymmetric3, GaborishInverse, TransformFromPixels,
DCFromLowestFrequencies, AFVDCT4x4, ComputePremulAbsorb, LinearRGBRowToXYB
and ToXYB objects, so the compared words are those the original encoder uses.
Competing NaN payloads are the one exception. The ordinary O3 archive object
and its ASan counterpart select different operands of the same additions in
the 8-point and larger DCTs of TransformFromPixels on native AArch64, and in
the AFVDCT4x4 basis sum (also inlined into AFVTransformFromPixels) on native
Linux x86-64. Neither graph is then a reference that one implementation could
match. Those requests use the observation unit `encoder_transforms_unit.cc`,
which instantiates the pristine enc_transforms-inl.h template with
source-scoped -fno-unroll-loops, O3, default contraction and all sanitizers,
as dct.cc does for the decoder. Both graphs agree there on both targets. Its
AFVDCT4x4 loop keeps the accumulator as the first addition operand: the x86-64
object adds the product into the accumulator register (SSE ADDSS returns its
first source when both operands are NaN), and AArch64 FADD returns its first
operand for two quiet NaNs. The Rust accumulation is an out-of-line
accumulator-first addition. DCFromLowestFrequencies agrees in both archive
graphs on both targets, including a signaling NaN that the archive passes
through a multiplication by one unquieted, so its competing requests stay on
the archive. The test-only GaborishKernel is
extracted verbatim from enc_gaborish_test.cc and hash-checked.
`tools/encoder_transforms_contraction.py` records the contraction map of
these five archive objects: it reruns each object's compile command to emit
the front end's IR (`-Xclang -disable-llvm-passes`) with line tables, compares
the `llvm.fmuladd` source sites with `tools/encoder_transforms_contraction.json`,
and requires fused instructions in a native AArch64 object exactly when it has
sites that the optimizer does not fold away, and none on x86-64. The front end
makes every contraction decision; optimized IR folds sites with constant or
identity operands and moves speculated sites to different debug locations in
the ordinary and ASan objects, so only the front-end map is a stable record.
Recorded `folded` sites have exact products (`2 * k`, `1 * v`).

The encoder heuristics unit `encoder_heuristics.cc` calls the archive's
Quantizer ComputeGlobalScaleAndQuant, SetQuantField, SetQuantFieldRect and
SetQuant, InitialQuantDC, InitialQuantField, AdjustQuantField, CfLHeuristics
and AcStrategyHeuristics, and the external-linkage HWY_SCALAR
EstimateEntropy, FindBest8x8Transform and FindBestMultiplier of the same
objects. Its `eqh-chain` request converts sRGB samples with ToXYB, pads them
with PadImageToBlockMultipleInPlace and runs these functions with
GaborishInverse in LossyFrameHeuristics' kSquirrel order for one serial
thread, without splines, patches, FindBestDequantMatrices or the no-op
FindBestQuantizer; it compares every intermediate checkpoint. The compared
domain is finite: NaN quant fields break std::nth_element's strict weak
ordering, and NaN or out-of-range values reach undefined float-to-integer
conversions in ClampVal and ComputeGlobalScaleAndQuant. The map of these four
objects is `tools/encoder_heuristics_contraction.json`, audited by the same
tool with `--map`. GetSomeTestImage supplies the corpus' test content from the
existing extracted helper.

The exported decoder C ABI is compared from the C side. One driver, compiled
against the pinned public headers only, replays the public decoder histories
with the same driver code as the original oracle. It is linked twice: against
the original archive and against the Rust static library. Both also link the
original default CMS library for JxlGetDefaultCms, which decode.h does not
declare; the original variant also links the original `jxl_threads` library,
whose runner functions the Rust library exports itself. Every history that
Rust replays in-process, with or without a parallel runner, also runs through
both executables, which must reproduce the original oracle's observation
exactly. A C unit of the driver measures every public struct
layout and enumerator and takes the address of every exported function. The
oracle build runs Cargo for the static library, with the profile and features
of the checked tests so that both share one compilation; Cargo decides
whether it is current, so a restored oracle cache relinks against the current
Rust sources. This is the only oracle program that links Rust code; the crate
itself still has no C or C++ build or link dependency.

> **Superseded on 2026-12-29 (issue #743):** The temporary `ferrisma-libjxl-abi`
> crate and the `jxl_abi_original` / `jxl_abi_rust` C ABI oracle drivers were
> retired as part of moving all codecs to Rust-only code. `jxl_oracle` now
> compiles `tools/oracle/header_layout.c` directly (`header-layout` command) so
> `tests/parity/header_layouts.rs` continues to verify every public `#[repr(C)]`
> struct layout, enumerator, and version macro against the pinned headers
> without building or linking any Rust static library. All public decoder and
> encoder histories compare directly between in-process Rust and `jxl_oracle`
> (including the 28-history all-features test in `tests/parity/encoder_public.rs`),
> and the smoke roundtrip runs in `tests/public_api_smoke.rs`.

The scalar Clang build retains upstream `lib/CMakeLists.txt`'s
`-fno-slp-vectorize -fno-vectorize` settings. They affect floating-point
reductions: allowing auto-vectorization changed LZ77 cost rounding, and ASan
then selected a different reduction loop. Both ordinary and instrumented
oracles must use the upstream settings. Rust SLP also combined three DC
reciprocals and an unchanged copy into a four-lane division, computing the copy
as `value / 1`. That quieted a signaling NaN in release while C++ retained its
original stored bits. Rust builds once mirrored the C++ settings with a
port-local `-C no-vectorize-slp -C no-vectorize-loops`; since 2026-11-16 they
build with the code generation that ships, and the copy is written so that no
vectorizer can turn it into arithmetic (see "The gate builds what ships").
Keep exact float-bit comparisons;
do not compensate with relaxed tolerances or changed reference algorithms.

Compile the unchanged scalar Gaborish implementation through its own
`tools/oracle/gaborish.cc` observation unit at scoped `-O0`. Clang 21 x86's
ordinary and ASan/UBSan `-O3` objects commute different additions in the nested
Highway expression, choosing different competing NaN payloads. One native
arithmetic contract cannot simultaneously preserve those different objects.
The isolated unit retains the original scalar operator bodies and their explicit
float-to-double/product/float checkpoints; every sanitizer flag stays active.
The original codec library and existing fixture units keep their build options.
Link maps must bind the real GetGaborishStage and ProcessRow to this dedicated
unit; no stage/factory algorithm is supplied by the adapter. Review this numeric
configuration and its exact exceptional-value evidence after source, compiler,
target, linker, or instrumentation changes. It establishes no performance parity.

The scoped `-O0` setting does not by itself prove stable constructor operand
order: Clang 21 x86 plain code multiplies each normalized weight with the
reciprocal in the destination operand, while ASan/UBSan code commutes the first
two weight products and retains reciprocal-first for the third. Native captures
of the competing signaling/quiet filter-pair observations agree between both
complete original builds. Keep the complete ordinary and fully instrumented
original oracle comparisons on native hardware as separate gates. QEMU's x86
arithmetic selected the same larger
quiet-NaN payload in either operand order, so its passing exceptional-value
comparisons cannot establish native x86 payload parity. Captured native words
must come independently from those actual original stage/factory objects;
temporary probes or Rust outputs cannot supply expected words.

The frame fixture translation unit uses Clang/GCC `-fno-access-control` to
observe and seed the original private state at internal boundaries. This is
limited to the test adapter and does not change declarations, layouts, source
files, or runtime algorithms. Do not replace private methods with test versions
or rewrite source access specifiers. Omit source-indeterminate state until the
original algorithm initializes it. Observe writer bits through a padded scratch
copy so inspecting an intermediate result does not alter the real writer.

Frame fixtures follow the original caller's lifecycle: shared trees/tokens and
histograms belong to the non-streaming path; streaming uses local generic
streams. Internal callers must satisfy source preconditions before observation.
Undefined source inputs or invalid lifecycle combinations do not become passing
Rust behavior by suppressing sanitizer failures or changing reference routines.

The shared-state frame fixture calls the complete original ComputeEncodingData
for state/group observations, then independently calls EncodeFrameOneShot and
its real output processor for complete frame bytes. The native side calls its
translated fixed-profile ComputeEncodingData and independently its complete
one-shot frame boundary. The image fixture calls the original codestream-header
block and one-shot encoder, then the public C++ decoder on both source and
supplied native streams. It compares exact raw codestream bytes, original
integer samples, metadata, and auxiliary statistics. Complete Rust image
decoding remains a separate acceptance gate. Small DC-reader fixture spans use
real backing storage with
eight leading and trailing bytes while preserving their original span length
and contents. This keeps the source end-minus-eight pointer inside its backing
allocation and represents a non-null empty stream rather than the null-reader
sentinel. The source reader and its status/close algorithms stay unchanged.

Keep Quantizer's constructor/recomputation boundary stable in the reference.
Clang's ordinary release build inlined the default constructor's arithmetic
and reduced multiplier-by-one operations to stored copies. ASan's higher
inlining cost retained the RecomputeFromGlobalScale call and quieted signaling
NaNs. Assembly inspection verified both paths. Compile only the original
quantizer.cc with -fno-inline-functions so both reference variants execute the
source recomputation. CMake 3.18 is required for that source's directory-scoped
option. Rust marks RecomputeFromGlobalScale inline(never) for the same reason.
This pins one reproducible numeric configuration while keeping all original
source routines, scalar algorithms, and exact comparisons. It does not establish
performance parity. Review this boundary after compiler/source changes; do not
replace it with NaN-bit rewriting or relaxed comparisons.

Observe NoiseParams::HasAny through a separate reference translation unit with
-fno-unroll-loops. On AArch64, Clang O3 otherwise replaces the early-return loop
with a chain of FMAXNM instructions. A signaling NaN in the final lane makes the
reduction return false even when an earlier value exceeds the threshold; the
source loop returns true at that earlier value. Keep the original header and
method unchanged and retain all exceptional-value cases. This compile setting
is limited to the noise observation unit; it does not alter the codec library
or other fixtures. Review it with compiler/target changes.

The modular frame decoder fixture calls the original DecodeGlobalInfo and
MaybeDropFullImage on original encoder payloads. It explicitly seeds otherwise
indeterminate constructor flags/code scalars before comparing partial state.
Only globally decoded channels expose samples; the first oversized non-meta
channel ends that initialized prefix. The remaining channels retain real
allocations without observing their undefined source contents. Local generic
encoder streams exercise the no-shared-tree branch and metadata/channel shifts.
Repeated calls preserve existing owners and tables at the original checkpoints.
The fixture supplies frame metadata and the reader's initial bit position;
it does not claim complete frame/image decoding.

Render fixtures derive callback stages from the original abstract stage and
run the unchanged simple pipeline and image writers. They include upstream's
unmodified interpolation test stages; native fixture stages translate those
tests rather than replace production pipeline code. Callback probes supply
defined failures and dimension transitions to compare scheduling and partial
state. The adapter TU uses -fno-rtti to match upstream CMake's class hierarchy;
the original library omits base type information. This is limited to that
adapter, alongside its existing access-control option. No runtime algorithm or
source access declaration is changed. Observations omit undefined padding and
unfilled groups. Image setter fixtures initialize their input pixels before
testing ownership and post-assignment errors.

The dedicated XYB fixture translation unit includes pristine stage_xyb.cc and
its dec_xyb-inl.h helper and compiles with source-scoped -O0, alongside the
existing access-control/no-RTTI fixture options. Its original factories and
stage methods bind from this object; the archive does not supply a second XYB
implementation. Ordinary optimization commutes competing-NaN operands
differently after ASan inserts matrix-load checks. For example, a quiet-NaN
matrix coefficient multiplied by an independently produced canonical NaN
selects a different payload between the original optimized ordinary and
sanitized objects. A small noinline adapter alone does not remove this drift.
The isolated -O0 setting retains the original scalar expression operand order
for both configurations, including the actual stage, without replacing any
source routine or changing the original codec-library/other fixture settings.
All sanitizers and every raw-parameter/exceptional-value case remain enabled.
This is a reproducible numeric reference configuration, not a performance
comparison or a change to an existing source algorithm/optimization. Review it
with compiler/target/source changes; do not replace it with NaN rewriting or
relaxed comparisons. Ordinary and instrumented complete-image parity remain
separate required regression gates.

Select libc++ explicitly for the Linux Clang reference and install its
development packages in CI. The translated palette sort preserves the recorded
libc++ non-arithmetic specialization; silently selecting libstdc++ compares a
different algorithm with a different equivalent-element order. The complete
existing sort and codec corpus remains enabled for the selected library.
Other standard-library algorithms/configurations require separate translation
and evidence. This does not add a C++ dependency to the Rust library.

The frame-finalization fixture allocates backing storage for an empty group
through the original BitWriter::WithMaxBits without writing bits. Its vector
append calls memcpy even for a zero-byte span when other groups are nonempty;
Linux's nonnull declaration rejects a null source. Supply a real zero-length
span rather than suppress that sanitizer check or remove empty-group cases.
The original writer and codec source stay unchanged.

The AC quantization fixture calls the unchanged original DequantMatrices
library, matrix, cache, and decode methods through quant_ac.cc. Its scoped
-fno-access-control option observes initialized cache masks and offsets without
changing source declarations or layout. All numeric compiler and sanitizer
flags remain the same as the complete original library. Original AC encoding
and modular frame encoding generate local and real shared-tree RAW streams for
decoder comparisons; they do not implement a Rust encoder or runtime fallback.

Failed non-RAW table parsing can retain the old Library mode after writing a
different overlapping payload member. The AC fixture copies the initialized
union object representation with memcpy before printing its float words; it
does not load an inactive floating member. Source-indeterminate coefficient
pointers and uncomputed table slots remain unobserved. Empty reader fixtures
retain real padded backing while preserving their zero logical length. An empty
writer receives no zero-bit Write call and its unused span is not read. These
are source caller/lifecycle preconditions, with no sanitizer suppression.

Exceptional AC matrix cases keep geometry finite. A single distance band
bypasses FastPowf, allowing strict comparisons of NaN seed weights divided by
independent signed quiet/signaling NaN multipliers in DCT4/DCT4X8. AFV direct
weights and single-band submatrices exercise NaN words while its interpolation
bands stay finite. Do not feed NaN/negative bases to FastLog2f, whose original
source explicitly leaves those inputs undefined. Ordinary and fully instrumented
reference graphs remain separate gates for these unchanged operand expressions.

The dedicated dct.cc observation unit calls pristine scalar DCT/IDCT,
TransformToPixels, LowestFrequenciesFromDC, and strategy order methods. Compile
only this new unit with -fno-unroll-loops, retaining O3, default contraction,
and every sanitizer. Native AppleClang 21 AArch64 otherwise unrolls the ordinary
identity residual into FMSUB while its instrumented loop uses FMADD with a
negative finite scale, choosing different NaN signs. Both selected original
objects retain FMADD and agree on the complete focused corpus. Comparison with
the saved default ordinary adapter preserves every finite-input observation,
including 192 subnormal/cancellation/signed-zero requests and all initialized
coefficient, output, and scratch words. The exact original observations and
native mapping are recorded in ADR 0003. Disabling contraction was rejected
because it changed 21 finite identity requests; fast contraction was rejected
because it changed finite DCT/LLF results and retained instrumented NaN drift.
The original archive and existing fixtures keep their flags. Complete native
ordinary and instrumented graphs remain separate required gates; review the
configuration with compiler/source/target/instrumentation changes.

Observe pristine compressed_dc.cc through a dedicated vardct_dc.cc translation
unit compiled at scoped -O0 with all sanitizers active. Optimized native AArch64
ordinary and ASan objects commute competing NaN operands in adaptive smoothing
and produce different payloads from identical initialized inputs. The selected
ordinary/instrumented observers agree on all 1,322 captured fixture requests;
all 1,202 finite requests also agree with both unchanged optimized archives.
Retain every exceptional request and exact word. Link maps must bind the actual
public AdaptiveDCSmoothing/DequantDC and scalar implementations from this selected
unit for complete decoder observations too; an isolated observer alone does not
establish whole-image parity. The original archive and earlier fixture flags
remain unchanged. This preserves a reproducible source configuration without
claiming performance parity. Revisit after source/compiler/target changes.

Native x86_64 Linux dequantization exposed a second configuration-dependent
operand order in the new isolated DequantLane observer. In the same mode-4
request, the ordinary original B[56] is 0x7fc12345 while ASan/UBSan is
0xffc98765. Both original graphs choose 0xffe98765 for X[7], unlike the native
ARM64 residual-first observation. These are independent captures from run
41410474499; changing Rust alone cannot reproduce both B observations.

On x86_64 Linux, compile only dequant.cc with -O0, keeping its hash-checked
pristine scalar bodies, every sanitizer, all earlier adapters and actual decoder
archive objects unchanged. Native x86 correlation sums retain prediction-first
addition through an out-of-line binary32 boundary; ARM mappings stay unchanged.
The complete exact corpus remains mandatory. The Linux diagnostics additionally
recompile that identical adapter at its default -O3 and relink against the same
remaining objects without mutating the tested graph. Compare all 448 finite
requests against each default graph and require the selected ordinary/ASan
objects to agree on all 546 finite/exceptional requests. Assembly inspection is
supporting evidence; native CI is the acceptance gate. Review this scoped
configuration again after source, compiler, target or instrumentation changes.

Compile the pristine scalar EPF stage in its dedicated `epf.cc` observation unit
at scoped `-O0`, with every sanitizer active. Native ARM default optimized ordinary
and instrumented archive objects disagree on 107 of 3,672 identical row requests.
For request 1,299, pass one output word 61 is `0x7fe54321` ordinarily and
`0x7fc98765` under ASan/UBSan. A Rust operand mapping cannot reproduce both
objects simultaneously. The selected unit supplies the real public factories
and stage methods, including for complete-file observations; source routines and
the original archive remain unchanged.

The durable EPF reference audit relinks the exact adapter against each untouched
default archive, retaining every original compiler and sanitizer argument and
using temporary objects only. It verifies original factory bindings, requires all
4,152 finite-arithmetic rows to match both default graphs, and requires all 6,936
selected rows to agree between ordinary and instrumented graphs. Keep exceptional
float words exact and revisit this configuration with source/compiler/target or
instrumentation changes. This is a reproducible numeric reference configuration,
not performance evidence.

Observe pristine `alpha.cc` through its dedicated translation unit with scoped
`-O0 -fno-inline-functions`. On native x86_64 Linux, additionally use
`-ffp-model=strict`; retain the original contraction configuration on ARM.
All six actual public alpha symbols, including complete-file calls, bind to
this exact source unit. Source bodies, archive flags and sanitizers stay intact.

The earlier no-inline configuration retained ARM std::max's original comparison
instead of optimized FMAXNM, but native Linux still exposed competing NaN drift.
Neither disabling unrolling nor O1 stabilized its ordinary/instrumented graphs;
O0 alone retained twelve mismatched requests. Actual strict-O0 native source
objects agree on all 1,928 diagnostic requests, and all 1,632 finite requests
match both untouched optimized graphs in
native run 41446120185 (retired libjxl-rs repository).
Strict-O3 still differs on 68 requests. Native disassembly confirms that strict-O0
retains the literal outer subtraction in new alpha and foreground-first addition;
non-strict O0 can negate the product and add one, changing a NaN sign. This source
configuration resolves an observed ambiguity rather than defining NaN bits.

ARM's selected O0 source objects also preserve every finite default word.
Applying strict FP there changes 272 finite requests by disabling source FMA
contraction, so that configuration is excluded on ARM. Rust retains the selected
source contraction on ARM and literal separately rounded operations on x86.
Local out-of-line arithmetic boundaries retain operand order without assembly,
NaN bit rewriting or additional target-feature assumptions.

`tools/alpha_reference.py` verifies the exact target configuration and all public
symbol bindings. It requires 1,944 selected finite/exceptional observations to
agree across ordinary and fully ASan/UBSan graphs, including 24 independent RGBA,
weighted-add and multiply requests with competing operands. All 1,632 finite
requests must match both untouched default archive graphs. Temporary relinking
removes only the selected object. The separate diagnostic retains actual native
object disassembly, binding maps, exact requests and word deltas; candidates never
replace active source objects. Revisit after source/compiler/target/instrumentation
changes. This establishes numeric parity, without a performance claim.

A separate original-source boundary probe preserves all 24 zero-width blending
requests whose aliased extra-channel weighted-add calls memcpy with a null
temporary destination at `alpha.cc:70`. Native Linux UBSan diagnoses that call
even when the byte count is zero. Each instrumented Linux probe must positively
report that exact diagnostic. ARM and ordinary executions are retained as
platform observations; successful execution does not establish defined pixel
semantics. These requests have no C++/Rust pixel comparison. The remaining 360
blend requests, including 72 zero-width cases, retain exact parity, and direct
zero-count alpha calls use non-null backing.

The tree corpus also retains every one of its original 1,728 requests. A native
Linux instrumented run exposed the same alpha.cc:70 boundary during actual
AddOneRow/stage rendering. Original decoded positions, reference rectangles and
blendings independently predict exactly 48 aliased zero-size calls: one extra
channel with modes 5/6, or three extra channels with modes 3/4, render modes 1/2,
and the x=8 zero-width geometry, across all three prefixes and both association
settings. Preserve the other 1,680 requests byte-for-byte in exact parity, and
execute these 48 in individual original-only subprocesses alongside the previous
24 probes. A recognized diagnostic must be the complete non-recovering
alpha.cc:70 null-argument report; reject other stderr or failures.

tools/patches_boundaries.py extracts the actual Rust fixture generator, obtains
its entropy streams from the original encoder, and independently derives the
boundary set from original decoded metadata. It executes all 1,728 requests
separately in both original graphs and saves full stdout, stderr, statuses and
source-trigger evidence. Native Linux instrumentation must establish precisely
the predicted 48 diagnosed requests; successful ARM executions do not confirm
their pixel semantics. The prediction remains distinct from native confirmation
until that census completes. Every defined ordinary/instrumented observation
must remain exact. No source fix, sanitizer suppression, blanket filter or
silently skipped request is introduced.

The dedicated pristine `noise_stage.cc` unit uses scoped `-O0`, retaining every
sanitizer. Native ARM optimized ordinary and ASan/UBSan stages disagree on 66 of
756 original row requests. In the first competing-NaN request, Y/B sample words
are `0x7fe11111` ordinarily and `0xffe22222` under instrumentation. The selected
unit supplies the real stage factories/methods to component and complete-file
calls; noise generation/decoding and the original archive retain their flags.
`tools/noise_reference.py` recompiles that identical unit with only its scoped
`-O0` removed and relinks temporary graphs without replacing active objects.
All 504 finite-input rows must match both default graphs and all 1,134 selected
rows must agree. Exact exceptional words remain mandatory; no old comparison,
expected word, sanitizer or source algorithm changes. Review the configuration
with source/compiler/target changes. This establishes no performance parity.


Native Linux x86_64 chroma diagnostics (run 41445638463, Clang 21.1.8) retain
all 4,842 original requests and add 720 finite tiny-value, cancellation, and
signed-zero rows. The unchanged optimized ordinary and ASan/UBSan archives
disagree on 181 of these 5,562 initialized requests, including 104 simple
pipelines. Independent pristine stage_ycbcr.cc and stage_chroma_upsampling.cc
objects at -fno-unroll-loops or -O1 retain all 181 disagreements. At -O0 the two
original graphs agree on every request, and all 4,592 finite requests match
both unchanged optimized archive graphs exactly.

Only on Linux x86_64, compile two dedicated pristine stage translation units at
scoped -O0. Their real public factories also serve complete-file callers. Keep
the original archives, earlier adapters, contraction settings, and every
sanitizer unchanged. Other platforms retain the original archive binding:
native ARM ordinary and instrumented archives already agree, while selecting
ARM -O0 would change 182 exceptional observations despite finite equivalence.
The existing ARM captured cases and words remain unchanged.

tools/chroma_reference.py --audit verifies this platform-specific binding,
records object symbols, link commands, source/object/archive hashes, and saves
the unchanged default and selected observations from both graphs. Require all
5,562 selected requests to agree across instrumentation, all selected Linux
x86_64 observations to match independent pristine -O0 objects, and every
selected observation on other platforms to match the untouched default. All
4,592 finite observations must also match both unchanged default graphs.
Native diagnostics and acceptance run on Linux x86_64 and macOS ARM; final
Rust parity remains a separate gate. This configuration makes no performance
claim and must be reviewed after source, compiler, target, or instrumentation
changes.

The pristine scalar SpotColorStage observation unit uses scoped `-O0` only on
Linux x86-64. Native ordinary and ASan/UBSan `-O3` original objects disagreed on
3,074 of the existing 91,072 requests, including different RGB NaN payloads
within one row. Both the active observation unit and untouched archive objects
demonstrated that disagreement. Native independently compiled pristine `-O0`
objects agreed on every request and matched both default graphs on all 34,946
finite-input and 368 no-arithmetic observations. The finite-input corpus retains
overflow/cancellation results; no-arithmetic cases retain raw exceptional words
through factory queries, rejected extra spans and empty valid rows.

`tools/spot_reference.py --audit --output <new-directory>` retains all actual
Rust-generated requests, actual factory/row link maps, default-archive and
independent selected objects, complete output words, and source/object hashes.
It requires ordinary/ASan agreement and every finite/no-arithmetic cross-default
comparison. The original archive, other units, sanitizer flags and ARM scalar
contraction keep their existing configuration. No strict-FP option is needed
for Spot. The dedicated native diagnostic workflow additionally runs Debug,
Release and Rust 1.85 against both selected graphs; those Rust results remain
a distinct acceptance gate from the original-source configuration audit.

The selected native source audit passed, while the original Rust Release build
still failed the exceptional-sample and repeated-row groups in both source
graphs. Debug and Rust 1.85 passed all five groups and four native regressions.
For the existing request `spot-sample 0 0 2143363909 2143363909 2143363909 0
4290917462 0`, both selected source graphs and independently rebuilt pristine
`-O0` graphs return RGB word `2143363909`; optimized Rust returned `4290917462`.
Linux x86-64 therefore retains each source multiplication and final addition
through a separate binary32 function boundary. The subtraction and literal
operand tree stay unchanged; ARM and other targets retain their existing
contraction mapping. No request or expected word changes.

Native Rust acceptance requires the complete unchanged corpus against both
selected source graphs after this mapping. At the time, that meant Debug,
Release and Rust 1.85; it now means the optimized `checked` profile above, which
exercises the optimized code generation that exposed this difference.
The diagnostic workflow explicitly enables Bash pipeline failure propagation
while collecting every configuration's log. A successful source audit or overall
workflow conclusion alone is insufficient: verify all six actual test results
and exact request counts before the full local gates or integration.

Complete extra-channel fixtures call actual WriteCodestreamHeaders, EncodeFrame,
DecodeFrame, ConvertToExternal and ConvertChannelsToExternal. The selected
Spot/alpha public symbols serve these complete-file callers too. The independent
source audit verifies their link bindings and every source/dependency pin,
reproduces complete fixture bytes, retains actual native final-word captures,
and compares all complete/partial observations across ordinary and ASan/UBSan
graphs without changing active objects. Mixed per-channel sampling fixtures
rewrite only the original frame header/TOC on genuine 1x1 payloads; a zero-change
writer control reproduces original bytes and every channel's modular dimensions
remain 1x1. Reserved, unknown and invalid types use explicit finite bit mutations
of a genuine optional-channel file, selected by the actual source metadata
parser; their rejected type, status, consumption and initialized partial metadata
are observed rather than assigning those values new semantics.

Float16 ConvertChannelsToExternal stores scanlines through a typed
Span<hwy::float16_t>, requiring every row pointer to retain two-byte alignment.
The new padding-three export fixtures expose a real undefined source store on
row one, rather than codec rejection. Preserve all 888 original requests in an
independent original-only census, positively require the 528 actually reached
nonrecovering span.h:59 UBSan misalignment diagnostics, and retain the 360 defined
single-row/decode-error requests in exact parity. Add aligned padding-four
controls for every fixture, channel count and unpremultiplication choice. Keep
ordinary captures for all original requests without assigning semantics to
undefined writes. Uint16 output uses StoreLE16 byte stores and Float32 uses
byte-order memcpy stores, so their odd-stride requests remain defined and
unchanged. No sanitizer flag or source algorithm is altered.

Native run 41459406348 (retired libjxl-rs repository) confirms the corrected alpha and patch component on Linux and macOS. The independent Linux census executes every original tree request in each graph: ordinary execution diagnoses none; full ASan/UBSan diagnoses exactly the 48 predicted calls at alpha.cc:70. All 1,680 defined observations stay exact. This confirms the recorded source boundary and configuration; combined decoder integrations still need their own gates.


The complete output-stage observer calls the original public
GetWriteToOutputStage, not a forwarding bundle/DC writer. An independent map
requires that live factory and the actual scalar ProcessRow, PrepareForThreads,
GetChannelMode, GetName and destructor bind to the pristine stage_write.cc
include, and that manager initialization/allocation/free/aligned creation bind
to memory_manager_internal.cc in the original archive. The scalar helper
factory may be inlined or dead-stripped; it is not falsely claimed as a separate
live binding. Both optimized graphs retain their original numerical flags and
all nonrecovering sanitizers. Only the data-only observer uses scoped access
visibility and RTTI flags. Compiler identity, actual libc++ version and reverse
vector destruction order are recorded on Linux and macOS.

All 4,004 defined output/manager requests compare the complete initialized wire
observations, including actual callback data/opaque/owner identity, allocation
and failure order, strides, padding, tails, retry behavior and cleanup. Nine
immutable independently captured original cases additionally run without the
C++ feature. Original-only boundary probes do not invoke Rust on undefined
source calls: depth 31 reaching 2^31 is positively diagnosed at Highway
base.h:2459:27, and oversized uint32 shifts at stage_write.cc:551. Every first
introduced depth-31 request remains accounted for: 96 initial defined requests
stay exact; 96 synthesized-alpha requests retain individual positive diagnostics.
Real-alpha controls add the corresponding defined two/four-channel coverage.
All 48 new defined requests from the second extension remain exact as well.
The full 560-request source-only census also retains the explicit value-one
and oversized-shift probes, with per-request stdout/stderr and classification.
No blanket depth exclusion, expected-word rewrite, sanitizer relaxation or
upstream-source change is permitted. Review this boundary after source,
compiler, target or instrumentation changes.


The decoder signature/box-header observer compiles five exact source fragments
and calls the actual archive JxlSignatureCheck. Every generated fragment must
match its complete pinned source body, notice and original line mapping. The
audit checks exact original/observer optimization and nonrecovering sanitizer
options and resolves executable code addresses to their live archive/adapter
objects. Dead symbols and unwind rows cannot establish those bindings; compiler
cold suffixes are distinct symbols, not duplicate definitions of the entry
point. Relinked audit binaries do not replace the active oracle graph.
The skcms transfer/matrix boundary calls unchanged public functions from the
original CMS archive, with a scoped x86 concat observer described below. The
observer contains raw-word protocol and public calls, including actual
same-pointer inversion and null destinations. The original deprecated HLGish
shim reaches the archive's scaled constructor. Maps verify all 16 original
entry points in skcms.cc. Both optimized archive graphs retain their numerical
options and full nonrecovering instrumentation.

Native Linux Clang O3 ordinary and ASan concat objects disagree on 64 of the
432 new paired-NaN requests. Preserve every old request and the complete
ordinary/instrumented investigation. Observe this single complete original
function in a hash-verified, symbol-renamed extraction at scoped -O0. Its body,
source line mapping, types and instrumentation stay unchanged; the original
archive and every other source unit keep their options. The independent native
optnone investigation agrees across all 207,144 requests; each graph differs
from its prior O3 observations on 48 new paired-NaN requests only, with no
changed finite word or prior request. Retain those changes and original captures
rather than replacing expectations with Rust-derived words. Native admission
must bind the extracted body to its live object, reproduce the independent
captures, and compare every old concat observation with the unchanged archive.
Rust preserves the observed scalar multiplication/addition checkpoints. ARM
keeps the original archive's contracted operations and operand order. This
reference configuration establishes no performance parity and must be reviewed
after compiler, target, source or instrumentation changes.

Transfer coverage retains the initial 86,696 defined requests and adds 8,262
defined exceptional-parameter cases and 24,310 actual in-place inversions. The
complete original exceptional census retains all 8,624 requests: 362 positively
reach the NaN-to-int32 conversion in skcms_internals.h:149 and have no defined
Rust result. Every original-only request is recorded individually in both
source graphs; no parameter-word class is silently dropped or normalized.

Matrix coverage retains every one of the initial 71,226 source requests,
including the four initially failing infinity/NaN-sign observations. Its binary
fixture encodes input words only, with the original text hash in its manifest.
Another 16,200 paired exceptional-entry inversions and 18 standard-primary/null
output calls remain exact comparisons. Expected results always come from the
actual original functions. Source assembly records the original ARM contraction
and pre-negation checkpoints; Rust preserves those checkpoints explicitly.
Native Linux/macOS validation remains required before accepting this boundary.
ICC parsing, nonlinear curve fitting, pixel transformation, JXL default CMS and
complete-image profile admission remain separate source closures.


### skcms nonlinear fitting source context

Public ApproximateCurve, MaxRoundtripError and AreApproximateInverses bind to the
unchanged complete CMS archive. Direct observations of rg_nonlinear,
gauss_newton_step, max_roundtrip_error_checked and fit_nonlinear use a separate
pristine skcms.cc include executable. Its actual original compiler command is
retained, changing only the test observation TU/output and adapter-only defines;
all original optimization and nonrecovering sanitizer flags remain active. The
original archive supplies only its baseline transform dependency to that helper.
Actual live code addresses must map to the expected objects, excluding dead
symbols and unwind FDEs. The complete public request subset must agree between
archive and whole-include contexts and between ordinary/instrumented originals.

The ARM degenerate two-point nonlinear segment contracts the final subtraction
in `b = eval_curve(...) - a * index * dx`: the first product rounds and the
scaled subtraction uses FMADD. The Rust mapping preserves those checkpoints.
All five initially differing requests remain in the input inventory, including
error-slot aliases; source flags, expected words and finite comparisons do not
change. This establishes numeric equivalence for the recorded source context,
not performance parity. Native target acceptance remains required.

The transfer/matrix source audit captures exactly its two registered operation
families. Curve-fitting and parser audits configure their own original private
helpers independently. Adding another skcms family must not make an existing
audit accidentally run that family's tests without its required observer, or
change the retained requests and observations of the original audit.
The skcms parser observer calls public functions from the untouched original
CMS archive. Private curve helpers use a separate executable that includes the
complete pristine skcms.cc. Its compile command is copied from that actual
archive object's command, replacing only the input translation unit and output
object paths. Compiler, target, optimization, numeric settings and nonrecovering
sanitizers stay identical. Link maps must bind public parser/getter symbols to
the archive, retain the private original bodies in the separate helper, and
exclude a duplicate archive skcms.cc object from that helper. Every public
request is also compared in the pristine helper's whole-Parse compilation
context, because private arithmetic can inline differently inside the parser.

Profile observations include initialized fields and retained non-pointer curve
words on failures, borrowed pointer relationships, native ABI layout, getter
boundary behavior, explicit profile zeroing, static pointer identity and setter
self-aliases. Original ICC files remain in the corpus alongside generated tag,
LUT, priority, malformed and truncation cases. Large-count source-only requests
require the exact original-file/line arithmetic diagnostic before any payload
bounds error. Their same-count defined controls remain exact comparisons.
No source, sanitizer option, existing case or expected source word is relaxed.

Parser source-binding verification cross-checks each actual executable nm code
address against its expected live object and text range. Mach-O dead symbols and
unwind FDE rows cannot establish a binding. GNU local helper addresses must lie
inside the directly linked pristine-include object's actual text extent. Exact
optimization and nonrecovering sanitizer tokens are checked in both graphs.


### skcms baseline transform source closure

The transform observer calls the actual archive Transform, destination-usability
and approximate-profile/TRC APIs. A separate pristine skcms.cc include observes
private selection, destination preparation and reference CICP helpers, and calls
the original linked baseline::run_program for direct stages. Both contexts use
the original O3/DNDEBUG commands and complete nonrecovering ASan/UBSan flags.
The audit compares all public requests between both compilation contexts and
retains ordinary/instrumented observations independently. It verifies live code
addresses and archive/observer object ownership, exact private compile-command
substitution, actual baseline-object disassembly and complete format/op names
against the pinned headers. On x86_64 Clang it additionally requires the
enabled original HSW/SKX engine objects with their exact ISA options and live
bindings, and retains their disassembly. Elsewhere it requires both
SKCMS_DISABLE definitions.

The 151,592 transform inputs supplement all inherited transfer, fitting and
parser requests. They include all 42 formats, alpha combinations, zero/tail
lengths, same-address and partial overlap, actual original ICC files, generated
profiles, malformed guards, CICP priority and PQ/HLG parameters, profile mutation
and failure states, direct stages/CLUT grids, all half words and integer rounding
neighbors. Genuine uninitialized C++ and Rust contexts exercise source-defined
g-only classification, per-op TF fields and dimension-prefix grid points.
Whole inactive objects are never materialized merely to compare them.

A profile's previous pointer words can overlap a later active parametric
function. Observer pointer normalization applies separately to the old and new
active branches before computing representation changes. It normalizes only
address identity/borrowed offsets; it does not mask or canonicalize initialized
post-call function words. Failure snapshots retain every initialized field and
partially retained pointer state.

The initial 11,448 preflight requests and 148 initial numeric failures remain
regressions. Actual ARM assembly establishes rounded m1*g followed by the
original m0*r and m2*b contractions, XR packing and Lab contraction checkpoints.
Later exact agreement does not replace those requests or change source flags.
Existing transfer/parser source-UB censuses remain independent and unchanged.
Native Linux/macOS and complete JXL ICC/HDR files remain acceptance boundaries;
a passing local baseline helper suite does not complete default CMS integration.

The private curve selector retains signed int channel counts and its original
post-decrement condition. Negative counts other than INT_MIN perform no curve
or output access, including high-bit u32 A2B/B2A counts converted to int while
preparing a zero-pixel program. Same-path defined controls retain unknown curve
and CLUT payloads. Three direct/A2B/B2A INT_MIN requests require the actual
nonrecovering source skcms.cc:2536 signed-decrement diagnostic; ordinary
observations are retained without becoming Rust expected values. No broader
high-bit count range is excluded. All earlier numeric requests remain paired.


## Default CMS archive and private contexts

Compile the default CMS public observer with the actual selected jxl_cms.cc
compiler command, changing only the adapter translation unit and output path,
and link the untouched original CMS archive. A second observer includes the
complete pristine jxl_cms.cc with that same command and links its original
dependencies. Its public callbacks must agree with the archive context and both
ordinary/nonrecovering ASan+UBSan graphs. Retain exact statuses, external fields,
partial failures, aligned thread-view pointer relationships, all initialized
sample words and cleanup order. Private helpers retain their actual source
functions and source-defined prefix-only context/descriptor cases.

The source audit must verify live function addresses/object owners, unchanged
source/archive/object hashes, actual compiler/instrumentation commands, complete
retained requests and compiled-object arithmetic evidence. MatrixProduct retains
its float-zero initialization and three accumulation/write checkpoints, including
actual input/output aliasing. Native contraction evidence supplements exact
observations; it does not justify changing source flags or expected words.

Keep the twelve initial HLG NaN Rust panics alongside their successful actual
ordinary/ASan source observations. The selected NDEBUG source has no active HLG
JXL_DASSERT at those two sites. Removing only the corresponding Rust assertions
requires an explicit unchanged-arithmetic proof and complete inherited corpus
retention. Do not classify those successful source calls as undefined or remove
them from paired comparisons. Whole alternate-profile/ICC/HDR decoding and both
native platforms remain separate required acceptance gates.

Retain genuine callback probes with unknown inactive interface/descriptor
members, callback/data replacement, ICC-span replacement between calls, early
failure, nonzero success and active-field-only external outputs. Observe every
callback input byte and every initialized returned field, call order, descriptor
state and row output. Normalize only function/data identity tokens and buffer
alignment or relative pointer offsets. The eight initial callback row failures
remain mandatory: actual original ordinary/instrumented contexts agree, and
actual baseline-object instructions expose a rounded G product followed by R
and B FMAs in both skcms OOTF directions. An ARM checkpoint correction requires
the complete inherited corpus and all six final gates again; helper success
does not establish whole-file ICC/HDR admission or native two-platform closure.

The direct numeric corpus also retains all 854 initial CIExy NaN payload
differences. Both actual source graphs agree, and the actual private-object
FMUL operand order determines the target representation checkpoint. Compare
all returned float/double words exactly. Keep the original observations and
input hashes; pointer identity normalization never applies to numeric values.

Empty callback replacement vectors preserve their selected libc++ null data
pointers in both observers. Eight original callback cases expose the target's
initial null+zero slice abort; retain their full diagnostics and unchanged
requests/source observations. The corrected empty-copy path requires fresh
complete gates, not acceptance from a preceding runtime freeze.
The concatenation diagnostic additionally retains 432 defined calls with paired
quiet/signaling NaNs at every output-cell/product-term position. Both native ARM
original graphs agree on every word. All 24,324 existing concatenation inputs
and their captured outputs are retained byte for byte. The actual ARM source
object keeps A before B at the rounded middle product and both FMADD sites;
non-inlined Rust checkpoints retain that order in all three build profiles.
The paired inputs also run as a permanent exact differential group, and a
separate native ARM regression checks independently captured original words.
Native Linux operand selection and full native acceptance remain open until
both original graphs and all Rust profiles pass the same complete inventory.

## Monorepo amendment, 2026-11-10

[Ferrisma ADR-0026](../../../../docs/adr/0026-codecs-in-one-repository-and-workspace.md)
supersedes the former repository-local workspace, profile and development
toolchain placement. This package uses the root workspace and lockfile. The
original compiler compatibility promises and independent reference comparisons
remain; handwritten ports explicitly use stable Clippy and their MSRV jobs.
Shared profiles retain the numeric and unwinding requirements of each port.
Active workflows now live at the Ferrisma repository root.

## Row-granular arithmetic boundaries, 2026-11-12

The render stages' local out-of-line Add/Sub/promote/product boundaries now
sit at row granularity (`render_pipeline/scalar_rows.rs`) instead of per
element in XYB, Gaborish, EPF passes 1 and 2, YCbCr and chroma upsampling.
Each kernel is `#[inline(never)]` and performs one IEEE operation per lane
(AbsDiff: Sub, then the sign-bit clear of Abs) with both operands loaded from
slices in the source order; promotion stays in a separate kernel from the
product, and scalar operands are broadcast rows, never constants or
arguments. Target-specific operand orders keep their `cfg` split. This keeps
the operand-order and promotion contract above without assembly or NaN
rewriting. Evidence: unit tests compare each kernel and the XYB row kernel
with the previous per-element helpers bit for bit on adversarial pairs and
triples (and assert that the corpus observes operand order and promotion);
the existing exceptional-word stage comparisons and the complete test stage
pass against the pinned original. Re-evaluate together with the other
boundaries after a compiler, target or source change; a fused per-lane
kernel would need its own codegen evidence (see section 9 of
`docs/benchmarks/v1.0-jxl-performance-analysis-2026-11-12.md` at the
repository root).

### Amendment: AArch64 only, 2026-11-12 (late evening)

The row kernels above are not exact on x86-64. Hosted Linux x86-64 CI failed
the `scalar_rows` unit test at `add_abs_diff` and the EPF competing-operand
oracle parity test (208 mismatches, all NaN payloads). Under Rosetta 2,492
of 15,625 adversarial triples differ, all of them in lanes where both words
are NaNs. LLVM treats `fadd` as commutative and gave the fused loop's
accumulator to `addps` as the second source, and x86 keeps the first
source's NaN. The claim that loading both operands prevents commuting
therefore held on AArch64 only. No Rust source form pins the operand order
of an inlined `fadd`.

Decision: the row kernels and the XYB row kernel are compiled only for
`target_arch = "aarch64"`. Every other target calls the previous
per-element `#[inline(never)]` helpers once per lane through the same kernel
signatures, and XYB calls `xyb_to_rgb` per sample. Both are exact by
construction. Upsampling's arithmetic pass and the FromLinear stages keep
their pre-row-span loops off AArch64, because their arithmetic is inline.
Noise, modular and RCT row spans stay on every target: their arithmetic is
out of line or integer. Consequence: x86-64 does not get the R2 speedup.
Evidence and the per-stage table are in the addendum to section 9 of
`docs/benchmarks/v1.0-jxl-performance-analysis-2026-11-12.md`.
Re-evaluate when an x86-64 kernel has codegen evidence of its own (as
section 10 of that record gathered for the per-size DCT), or after a
compiler or target change. Hosted x86-64 CI (`codecs (jxl, ubuntu-24.04)` and the JXL deep
check) is the acceptance gate for this amendment.

### Amendment: pre-work render stages off AArch64, 2026-11-12 (night)

The per-lane fallback of the previous amendment was exact but slower than
the code it replaced. Hosted run 43303279681 measured the libjxl-rs VarDCT
decode on the same Blacksmith x86-64 CPU model at 3,670 ms (12 MP) before
the render-stage work, 1,737 ms with the inexact row kernels, and 4,972 ms
with the fallback; the lossy e7 d1 encode got slower too
(`docs/benchmarks/v1.0-ci-performance-2026-11-12.md`, last section).

Decision, superseding the per-lane fallback: on every target other than
AArch64, `render_pipeline/mod.rs` loads the XYB, Gaborish, EPF (all
passes), YCbCr, chroma upsampling, upsampling, FromLinear and noise stages
from `render_pipeline/pre_r1/`, byte-for-byte copies of those files at
`93c5281f` (`#[cfg_attr(not(target_arch = "aarch64"), path = ...)]`),
except one Clippy 1.100 lint `#[allow]` on the EPF `process_row`. The
`scalar_rows` module is compiled on AArch64 only and no longer has a
per-element fallback; its reference helpers are test-only. AArch64 compiles
the same row-span and row-kernel sources as before. Integer and allocation
changes stay on every target: lazily zeroed planes, the modular MA decoder
and inverse RCT row accessors, and the wrapper's crop-sized buffering.

Getting the row-kernel gains on x86-64 needs codegen evidence per kernel:
the emitted x86-64 instruction for every inlined `fadd`/`fmul` with two
possibly-NaN operands must take the source's first operand as its first
source (as section 10 of the analysis record required for the per-size
DCT), or the kernel must keep an out-of-line boundary that is shown not to
cost more than the per-sample stage. Re-evaluate after such evidence, or
after a compiler or target change. Evidence for this amendment: addendum
"pre-work render stages" in section 9 of
`docs/benchmarks/v1.0-jxl-performance-analysis-2026-11-12.md`. Hosted x86-64
CI (`codecs (jxl, ubuntu-24.04)`, the JXL deep check and the v1.0 CI
performance workflow) is the acceptance gate.

## NaN payloads leave the gate; one scalar path, 2026-11-13

Owner decision D8 (2026-11-13) supersedes the payload part of the
operand-order contract above and the three amendments of 2026-11-12: **NaN
payload bits are not part of the gate.** Every finite value, every infinity
and every signed zero must stay bit-identical to the pinned scalar original on
each target; where the original only copies data (lossless float samples, the
EPF sigma skip, float export), NaNs stay bit-exact. Evidence: the pinned
libjxl itself changes NaN payloads between its own scalar builds that differ
only in optimization level (123,110 words on arm64 and 116,971 on x86-64 in
the fact-finding replay of the captured oracle corpus, with no finite
difference for finite inputs); Highway's own test harness treats all NaNs as
equal; libjxl's encoder API forbids NaN and infinity input samples.

**Comparison rule** (`parity_eq` in `tests/parity.rs`). Two lines match when
they have the same tokens and every token is identical, except that (1) two
tokens that are both 32-bit words encoding a binary32 NaN, or both 64-bit
words encoding a binary64 NaN, are equal (the binary64 case since 2026-11-16,
as ADR-0041 section 3 prescribes for every compared floating-point word;
before, binary64 NaN words such as `default-cms-numeric 0`'s chromaticity
results were compared exactly). Since 2026-11-16 the CIE xy chromaticity
(`cie_xy_from_xyz`) is a plain multiplication instead of two AArch64 `fmul`
in inline assembly that pinned the original's operand order (ADR-0044), so
which NaN payload survives a product of two NaNs now depends on the
optimization level: the checked profile puts `factor` first as the
original's AArch64 build does, an unoptimized build does not. Two further
comparisons of that word therefore apply the same rule (1) to the port
against the original: `tests/default_cms_native.rs` (the 16 captured native
rows) and `tools/default_cms_reference.py` (the jxl-check audit, whose Rust
probe is an unoptimized build: 914 equalized words per graph in the
`numeric` family, every other word exact). The original's own observers must
still agree exactly, the expected values are unchanged, and
`JXL_PARITY_STRICT=1` restores exact text in the test. And (2) for a request that carries a NaN or infinity word, a token position is
not compared where the second scalar reference disagrees with the pinned one
after (1). Rule (2) is the owner's rule O1, recorded on 2026-11-13 as a
working rule and **confirmed by the owner on 2026-11-15 as the general rule**
([ADR-0041](../../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md),
"Owner decisions of 2026-11-15"; at the positions it excludes the port must
only not crash and not commit a memory error): for NaN or infinity inputs the original's own builds disagree
even on NaN versus number (EPF: 23,880 words on arm64 between the pinned and
the O3 build). The second reference is `tools/oracle` configured with
`-DORACLE_REFERENCE_PINS=OFF`: the same sources and Highway scalar
configuration at upstream's normal optimization level, without the per-TU
`-O0`, `-fno-unroll-loops`, `-fno-inline-functions` and `-ffp-model=strict`
pins; adapter-only flags and upstream's target-wide numeric flags stay.
`tools/check.py` builds it as `target/oracle-o3` next to `target/oracle`
(and as `target/oracle-o3-x86_64` with `--target x86_64-apple-darwin`). A
request without NaN or infinity words never excludes a position: the mask is
built only for exceptional requests, and `parity_eq` asserts that no word of
another request was excluded. Where the two references disagree on a request
with only finite inputs, the statistics record it; the first runs found such
words only in an `fs-decode` observation that also differs between two runs
of the same pinned build (unwritten memory in a simple-pipeline request that
the low-memory test does not compare to Rust). `JXL_PARITY_STRICT=1`
restores exact text comparison for diagnosis, and `JXL_PARITY_LOG=<file>`
records per-family mask and payload statistics. Unit tests with captured
NaN words compare computed NaN positions NaN-equal under the same switch and
keep copied and untouched words exact.

**NaN signs that reach a sign test are not payloads.** A NaN's sign decides
Highway's ZeroIfNegative (EPF weights, noise strength, DC smoothing factor),
so it can turn into a finite-versus-NaN output. The first full run under the
new rule showed this in EPF: with competing NaN channel scales, the inlined
SAD accumulation took the other NaN, whose sign kept a weight that the
original zeroed (117 requests). Those three stages therefore use
`base::float`'s `add_first_nan`/`sub_first_nan`/`mul_first_nan`/
`mul_promoted_first_nan`: the unchanged operation, plus a select of the first
operand's quieted NaN when that operand is a NaN, which is the result a scalar
FADD/ADDSS/FMUL/MULSS gives for two quiet NaNs in the source's operand order.
They inline; they change no finite or infinite result.

**What was removed** (the scalar path is now one implementation per stage on
every target; details in ADR 0003 and the 2026-11-13 section of the root
JPEG XL performance analysis): `render_pipeline/pre_r1/` and
`render_pipeline/scalar_rows.rs`; the `#[inline(never)]` per-element
helpers of XYB, Gaborish, EPF, YCbCr, chroma upsampling, noise, compressed DC,
alpha, AFV/identity IDCT additions, AFV DCT accumulation, quantizer
recomputation and dequantization; the x86-64-only and Linux-x86-64-only
operand-order splits (Gaborish weight normalization, YCbCr and chroma
`MulAdd`, spot color, downsampling sum, DC scale, gamut map, dequantization
CfL addition); the AArch64-only DCT/IDCT instantiation and the runtime-size
recursion of other targets. Contraction splits (`mul_add_f32`, the recorded
contraction maps) and every floating-point operation are unchanged.

Re-evaluate when the owner revises O1, after a compiler or target change, or
if a stage gains a new sign test on a computed value.

Amendment 2026-11-15: the owner confirmed rule (2) as the general rule for
inputs that contain NaN or infinity (O1, #246); the label "pending owner
confirmation" above is replaced by that decision. Not changed with this
amendment: the same label in the comments of `tests/parity.rs` and
`tools/oracle/CMakeLists.txt`, which are code.

<!-- encoder lossless streaming -->
## Encoder lossless streaming, 2026-11-15 (issue #223)

The lossless Modular profile of the public encoder at effort 2 runs through
the same `epub-run` histories as encoder steps 2 and 3; the oracle side
needed no new request kind, because the histories already reach every
setting (`uses_original_profile`, JxlEncoderSetFrameLossless, the buffering
and output-mode options, output processors, chunked input, the container).
Three rules apply:

- The original selects its path itself. With the default buffering (-1)
  CanDoStreamingEncoding takes EncodeFrameStreaming for a lossless kThunder
  frame of more than 8 groups, and its bytes differ from the one-shot path's
  (each DC group codes its streams with their own trees and histograms).
  Every expected byte therefore comes from the original run with the same
  history on the same host, never from the port and never from the one-shot
  path. `public_encoder_lossless_streaming_takes_the_original_streaming_path`
  records the evidence: the original's bytes differ from its `buffering = 0`
  bytes exactly when it streams.
- The existing one-shot histories of the fixed `LosslessThunderConfig`
  entry point (`src/jxl/enc_frame.rs`) stay unchanged. The public API reaches the
  Modular ComputeEncodingData through its own translation of the general
  function (`compute_encoding_data_lossless`, one-shot and groupwise), which
  these histories compare on their own.
- Sizes up to 4000x3000 run in buffer mode with chunks of at most 4 MiB, as
  the step-2 gate does, so that an observation stays a small multiple of the
  codestream.
<!-- end encoder lossless streaming -->

<!-- stable parity -->
## Results that depend on the Rust compiler, 2026-11-16

Every equivalence gate of this port ran on the pinned nightly
(`rust-toolchain.toml`), while users build with a stable compiler (the
port's `rust-version` and the product's, ADR-0040). On AArch64 the same
source gave a different result class on stable: for a signaling-NaN alpha,
`premultiply_alpha` returned a NaN where the original's `std::max(kSmallAlpha,
a)` keeps `kSmallAlpha` (`tests/patches.rs`,
`selected_original_alpha_max_retains_comparison_result`, failing with Rust
1.88, 1.93, 1.95 and 1.98.1, passing on the nightly and on 1.100.0).

**Cause.** `max_f32(a, b)` was `if a < b { b } else { a }`, the source's
operand order. rustc emits the same IR on every toolchain
(`fcmp ogt` plus `select`); the difference is in LLVM's AArch64 lowering.
When one operand is known not to be a NaN (here the constant `kSmallAlpha`),
LLVM 20 to 22 (Rust 1.88 to 1.98) turn the compare-and-select into `FMAXNM`,
which returns a quiet NaN for a signaling-NaN operand instead of the
constant; LLVM 23 (the nightly, Rust 1.100) keeps `FCMP`+`FCSEL`:

```
Rust 1.98.1 (LLVM 22.1.8)          nightly-2026-09-07 (LLVM 23.1.1)
  mov    w8, #847249408              mov    w8, #847249408
  fmov   s1, w8                      fmov   s1, w8
  fmaxnm s0, s0, s1                  fcmp   s0, s1
                                     fcsel  s0, s0, s1, gt
```

LLVM treats that rewrite as valid, because its `maxnum` may return a NaN or
the other operand for a signaling NaN (LangRef; upstream disabled and
re-enabled such folds in #170181 and #184125), so a later LLVM may bring it
back. x86-64 is not affected: `MAXSS`/`MINSS` return their second source on
an unordered comparison, which is the select's result.

**Extent.** Comparing the checked-profile `libjxl-rs` library's AArch64
assembly of Rust 1.98.1 and the nightly, 22 functions contained 29 more
`FMAXNM`/`FMINNM` (28 against 11 and 34 against 22). Six sites can pass a
loaded, possibly signaling NaN against a non-NaN constant:
`alpha::premultiply_alpha` and `unpremultiply_alpha`, the two alpha
multipliers of `dec_external_image`, `enc_heuristics_ar`'s
`min(5, butteraugli_distance)` (all through `base::float::max_f32`/`min_f32`)
and skcms `eval_curve`'s `fminf_(x, 1)` (`skcms/curve.rs`). Every other
`FMAXNM`/`FMINNM` in the Rust 1.98.1 build after the fix (38 in all) either
carries the explicit NaN test or takes a value produced by arithmetic, an
integer conversion or an earlier clamp, which is never a signaling NaN, so
it gives the select's result; that includes the inline `std::max`/`std::min`
ternaries of `Quantizer::clamp_val` and the `best_error` minimum searches of
`enc_heuristics_ar`. The other compiler-sensitive constructs were checked
and do not depend on the toolchain: rustc never contracts `a * b + c` on its
own (`mul_add_f32` is explicit), `f32::mul_add` is always fused, `as`
float-to-integer casts saturate on every toolchain, the three Rust
`f32::max`/`f64::min` calls (`enc_ma`, `enc_ac_strategy*`) take operands
computed from integers, which are never NaN, and libm calls (`powf`, `exp`,
`ln`, `cbrt`) go to the platform's library on every toolchain.

**Rule.** A floating-point min/max whose original semantics keep one operand
on an unordered comparison is written with an explicit NaN test of the other
operand, so that the result does not rest on the backend's choice of
instruction: `base::float::max_f32`/`min_f32`/`max_f64` (`std::max`/
`std::min`) and skcms's `fmax`/`fmin` (`fmaxf_`/`fminf_`). The test costs
one compare and one select; it changes no finite, infinite or quiet-NaN
result on any toolchain. Unit tests in both files pass the NaN words through
`black_box` against constants and fail with the previous spelling on Rust
1.98.1 AArch64. `hwy_scalar`'s Min/Max already test both operands; the SIMD
layer's `Min`/`Max` are the target instructions themselves.

**Gate.** `tools/check.py --toolchain NAME` runs the oracle and test stages
with that rustup toolchain in `target/rust-NAME`, including the Rust library
that the oracle's `jxl_abi_rust` links (`ORACLE_RUST_TARGET_DIR`); the C++
references do not change. A result counts only if it holds on the pinned
nightly and on the stable toolchains users build with (root
`docs/quality-gate.md`). The PR codec job runs the port's no-oracle
checked-profile tests at its `rust-version` and on current stable, on Linux
x86-64 and ARM64. The out-of-line boundaries that remain (skcms's matrix
product checkpoints) and the oracle's per-TU pins concern operand order and
the original's builds, not this lowering; the AArch64 stable run of the full
test stage passed them unchanged.

**Evidence** (AArch64, `tools/check.py --stage test`, live scalar and NEON
oracles). Before the fix: nightly-2026-09-07 1,148 passed, 1 ignored; Rust
1.98.1 1,147 passed, 1 failed (only
`selected_original_alpha_max_retains_comparison_result`: the red word is
`0xffe98765`, the quieted alpha NaN, where the test expects `+0`). After the
fix: nightly, 1.98.1 and 1.100.0 each 1,152 passed, 1 ignored (the four new
unit tests), with no other difference; `cargo +1.88 test --profile checked`
without the oracle: 449 passed. x86-64 is not measured here (Rosetta 2 was
unavailable); hosted `codecs (jxl, ubuntu-24.04)` covers it in the PR tier.

Re-evaluate after an LLVM upgrade of the pinned nightly or of the minimum
toolchain.
<!-- end stable parity -->

## The gate builds what ships, 2026-11-16

**Gap.** Since 2026-11-01 (`d48a9f9e`) the port carried a `.cargo/config.toml`
with `-C no-vectorize-slp -C no-vectorize-loops`, mirroring the original's
`-fno-slp-vectorize -fno-vectorize`. Cargo applies it only when it runs from
this directory, which `tools/check.py` and `jxl-check.yml` do; the engine, the
benchmark and every dependent build the crate from the workspace root, with
LLVM's default auto-vectorization. Every comparison with the original was
therefore made on code that nobody ships.

**What the flags protected.** One case: `DequantMatrices::set_dc_quant`
stored `1.0 / dc[c]` and the copy `dc[c]` in one loop, and the SLP vectorizer
merged the copy into the division as a fourth lane `dc[0] / 1.0`, which
quiets a signaling NaN that the original's plain copy keeps (a copy-only word,
ADR-0041 section 3, item 4). With the old spelling and no rustflags, x86-64
(Rust nightly-2026-09-07, `checked`, run under qemu-user) compiles it to one
`divps` over `[1, 1, 1, dc0] / [dc0, dc1, dc2, 1]`, and
`tests/quant_dc.rs` `dc_setter_preserves_signaling_nan_bits_in_its_unmodified_inverse_copy`
fails (`0x7fe23456` for `0x7fa23456`); with the flags, or on AArch64 with
either set, it passes. `cba1748f` already wrote the copy as a separate
whole-array copy (integer moves), which no vectorizer turns into arithmetic,
so the test now guards that spelling under the code generation that ships.
The LZ77 cost rounding named above concerned the C++ oracle's build; Rust
does not reassociate or contract floating-point operations without explicit
`mul_add`, so the vectorizers cannot change a non-NaN result.

**Decision.** The port has no Cargo configuration of its own; its gate builds
with exactly the code generation the workspace ships (profiles from the root
`Cargo.toml`, the toolchains of root `docs/quality-gate.md`, no rustflags).
`tools/check.py` refuses a `.cargo/config.toml` in this directory and notes a
run with `RUSTFLAGS`/`CARGO_ENCODED_RUSTFLAGS` set. The C++ references keep
upstream's `-fno-slp-vectorize -fno-vectorize`: they are the original's own
build settings. Where a Rust result could depend on the vectorizer, the port
writes the operation so that it cannot, as `set_dc_quant` does, instead of
switching the vectorizer off in the gate.

**Evidence** (`tools/check.py --stage test --no-fail-fast`, scalar and NEON
oracles, AArch64; the shipped-flag runs with `CARGO_ENCODED_RUSTFLAGS=` in a
separate target directory, checked with `cargo build -v`: no
`no-vectorize` in the rustc command line). At `c025520b`: nightly and Rust
1.100.0 each 1,152 passed, 1 ignored with and without the flags, the same
tests, and the same per-request diagnostic counts; `simd_public` and
`simd_threads` with `JXL_CONFORMANCE_CORPUS` (the pinned corpus) passed with
both sets on both toolchains; the release-only `from_linear` passed (4) with
the shipped flags. At `c832dbe4` (encoder SIMD selection on), with the
conformance corpus: nightly 1,166 passed, 2 ignored with and without the
flags, the same tests and diagnostics. On x86-64 (AVX2) the two flag sets
were not compared locally beyond the `set_dc_quant` case above; the evidence
there is the hosted gate, which builds with the shipped flags since this
change.

<!-- encoder reference -->
## Encoder: reference configuration, gate and numeric risks

Moved here on 2026-12-03 (issue #91) from the encoder plan of 2026-11-05,
whose [last version](https://github.com/sebastian-software/ferrisma/blob/8e88105c5d9d8bde22ae779688687ac01117c0be/codecs/libjxl-rs/docs/ENCODER_EXPANSION.md)
is in Git history. The plan's fourteen steps are issues #105 to #118; the
admission rule is in [ADR 0001](0001-mechanical-port.md). What follows is the
part of the plan that is a decision about the oracle.

### Reference configuration

"Byte-exact" for the encoder means byte-identical to the pinned original
built as this oracle builds it: scalar Highway (`HWY_COMPILE_ONLY_SCALAR`),
upstream's `-fno-slp-vectorize -fno-vectorize`, Clang with libc++, the
ordinary and ASan/UBSan graphs, on native Linux x86-64 and macOS AArch64. A
libjxl build with SIMD targets, such as a distribution package, can choose
differently in the float-heavy encoder heuristics and produce other bytes.
Expected bytes always come from the oracle on the same host, and stored
fixtures in ordinary Rust tests record their originating target. Bit-exact
output across CPU targets is not claimed ([PORTING.md](../PORTING.md)).

This is the scalar half of the gate. Since 2026-11-13 engine ADR-0041 adds
the other half, the port's SIMD path against the original's SIMD build at the
same level, which [ADR 0004](0004-simd-paths.md) records for the encoder
("Encoder path", "Encoder selection").

### What an encoder gate compares

An encoder change that widens the admitted profile compares all of these,
unless its issue says otherwise:

1. **Codestream and container bytes.** The complete caller history (setter
   statuses, `JxlEncoderGetError`, every `JxlEncoderProcessOutput` status and
   each output chunk) is byte-identical to the original public API for the
   same history. This includes small `avail_out` schedules (0, 1, 7 and 64
   bytes, then doubling) to cover `NEED_MORE_OUTPUT` resumption.
2. **Decode-back.** Rust output decoded by the Rust public decoder and
   original output decoded by the original decoder give identical events,
   metadata and pixels, and each output is also decoded by the other decoder.
   Byte identity already implies this; the check guards the harness and the
   decoder's admission of new features.
3. **Rejection.** Invalid options, out-of-range values, call-order errors,
   mismatched buffer sizes and pixel formats, and settings that contradict
   the basic info give the same statuses and errors, with no output.
4. **Checkpoints.** Internal fixtures with `-fno-access-control`, as in the
   frame fixtures above, compare intermediate state as exact float words or
   integers: XYB planes, quant fields, `AcStrategyImage`, CfL maps, EPF
   sharpness, coefficients, tokens, histograms and section sizes. One flipped
   heuristic decision changes every later byte, so a whole-file mismatch
   without checkpoints cannot be localized.
5. **Upstream tests.** The upstream tests a step covers become differential
   cases as described above for the decoder inventory: their helpers
   (`GetSomeTestImage`, `TestImage`, `test::Roundtrip`, `test::EncodeFile`,
   `EncodeImageJXL`) are extracted verbatim and hash checked, and exact bytes
   replace Butteraugli, size and pixel-distance expectations. Tests that read
   PNG or PPM testdata run on raw pixel fixtures: an independent tool decodes
   them once and records provenance and a hash
   (`tools/encoder_step1_fixtures.py`), and both encoders read the same raw
   buffer. The oracle does not build the extras image codecs.
6. **Configurations.** The same as for every other differential test of this
   record: the `checked` profile against the ordinary and the ASan/UBSan
   oracle graph. All existing corpora and expected words are retained, and
   the deep gate runs before any oracle, flag or audit change merges. (The
   plan asked for Debug, Release and minimum-version test runs; this record
   had already replaced those with the `checked` profile and a compile check
   at the minimum Rust version.)

An admission result is never counted as parity (ADR 0001). Without a parallel
runner the original's `RunOnPool` runs its tasks in index order on the calling
thread; every encoder gate is serial until `JxlEncoderSetParallelRunner` is
translated (#106), and encoder bytes must not depend on the runner or the
thread count.

### Numeric risks an encoder unit has to cover

- **Floating-point contraction.** Clang's default `-ffp-contract=on` fuses
  `a*b+c` into FMA on AArch64 but not on baseline x86-64. Rust uses an
  explicit `mul_add` where the AArch64 reference contracts and separate
  operations on x86-64 (ADR 0003). A ported encoder unit records its sites in
  a `tools/*_contraction.json` map from the front end's `llvm.fmuladd` sites,
  which `tools/encoder_transforms_contraction.py --map` audits and
  `tools/contraction_inventory.py` lists per unit
  ([ENCODER_CONTRACTION_INVENTORY.md](../ENCODER_CONTRACTION_INVENTORY.md)).
  Units without a map are listed there as `unrecorded`. The maps are no
  longer required for v1.0: under ADR-0041 the whole-encode and kernel gates
  compare with the original's SIMD build on both targets (closing note of
  #214, 2026-11-23).
- **Evaluation order and promotion.** Keep C++ overload resolution:
  `std::pow(float, float)` is `powf`, `std::pow(float, int)` promotes to
  double, and `0.79 / distance` is a double expression narrowed later. Keep
  operand order, `std::min`/`std::max` NaN semantics and unordered
  comparisons, as in the color matrices.
- **libm.** `std::exp`, `std::log`, `std::pow` and `std::cbrt` come from the
  host libm on both sides (glibc, libSystem), so parity is per host. Rust
  must call the function that the C++ overload selects (`expf` or `exp`), and
  compile-time folding of constant arguments needs the same exact-word
  evidence as runtime calls.
- **Heuristic sensitivity.** Integer outputs (strategies, quant values, tree
  splits) depend on float thresholds. A difference of one ULP moves a
  decision and rewrites all later bytes, which is why the checkpoint fixtures
  above are required.
- **SIMD-only paths.** The scalar Highway reference gives the one-lane
  semantics for Highway code (`HWY_FULL`, `HWY_CAPPED`, `MaxVectorSize`
  padding). `enc_fast_lossless.cc` bypasses Highway: its own
  `FJXL_ENABLE_NEON`, `FJXL_ENABLE_AVX2` and `FJXL_ENABLE_AVX512` defaults
  compile NEON on AArch64 and dispatch AVX2 and AVX-512 at run time on x86,
  so the scalar Highway setting does not reach a scalar path there.
  *Decision (2026-12-08, issue #111):* In `enc_fast_lossless.cc`, `kChunkSize`
  is 8 for scalar (`default_implementation`), 16 for NEON (`FJXL_NEON`) and
  AVX2 (`FJXL_AVX2`), and 32 for AVX-512 (`FJXL_AVX512`). Because
  `LLPrepare` rounds the sampled width `x_max` down to a multiple of
  `kChunkSize` and `ChannelRowProcessor::ProcessChunk` only starts or
  continues LZ77 zero-runs at `kChunkSize` boundaries, those chunk sizes
  produce distinct lossless bitstreams. Following engine
  [ADR-0041](../../../../docs/adr/0041-v1-quality-gate-equivalence-with-the-ported-original.md)
  and
  [ADR-0044](../../../../docs/adr/0044-no-assembly-acceleration-through-rust-intrinsics.md),
  the oracle's `SCALAR` build disables `enc_fast_lossless.cc`'s own SIMD
  switches (`FJXL_ENABLE_NEON=0`, `FJXL_ENABLE_AVX2=0`,
  `FJXL_ENABLE_AVX512=0`) so it executes the scalar path (`kChunkSize = 8`);
  the `NEON` build keeps `FJXL_ENABLE_NEON=1` (`kChunkSize = 16`); and the
  `AVX2` build sets `FJXL_ENABLE_AVX512=0` while keeping `FJXL_ENABLE_AVX2=1`
  (`kChunkSize = 16` on AVX2 CPUs, scalar fallback otherwise), capping
  `enc_fast_lossless.cc` at AVX2 like Highway's `HWY_AVX2` cap. The Rust port
  (`src/jxl/enc_fast_lossless.rs`) translates the scalar (`kChunkSize = 8`),
  NEON (`core::arch::aarch64`, `kChunkSize = 16`), and AVX2
  (`core::arch::x86_64`, `kChunkSize = 16`, AVX-512 off) paths and selects
  among them through `hwy::encoder_target()`, giving byte-exact parity with
  both the scalar and SIMD oracle builds on AArch64 and x86-64.
- **libc++ algorithms.** `std::sort`, `std::nth_element`, `std::stable_sort`
  and priority-queue order for equal keys follow the recorded libc++ version
  (`src/jxl/base/libcpp_sort.rs`, `libcpp_nth_element.rs`). Every new call
  site needs that mapping.
- **Corpus cost.** Efforts 8 to 11 and Butteraugli make cases slow,
  especially under ASan. Keep the images of the slow tiers small and
  partition them like the existing checked tests.
<!-- end encoder reference -->

## Workspace testkit runner note, 2026-12-17

Issue #551 moves the Cargo-built integration tests' line-oriented oracle pipe
runner (`tests/parity.rs`, `tests/simd_common/mod.rs`, `tests/simd_parity.rs`,
`tests/simd_public.rs`, `tests/simd_threads.rs`) into the unpublished,
std-only workspace dev-dependency `ferrisma-testkit` (`crates/ferrisma-testkit`),
preserving the exit-status-before-pipe-error diagnostic ordering (#252).
Standalone `rustc`-compiled Brotli tests (`tests/brotli_*.rs`), `tools/*_probe.rs`,
and the modules those probes include via `#[path]` (`tests/common/`,
`tests/support/`) stay self-contained without `ferrisma-testkit`.
