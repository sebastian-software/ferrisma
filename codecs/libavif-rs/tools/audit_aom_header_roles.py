#!/usr/bin/env python3
"""Audit AOM inline header roles, macro subjects, indirect calls, and scalar comparisons.

Closes the open correspondence-review items tracked under GitHub issue #147:
1. Direct production-header inlines, included test-header/template sites, and
   target-guarded host harness helpers across all 149 C++ test inputs and 20
   included test headers.
2. Production-header function-like macros invoked by the selected tests,
   including the Rust OD_DIVU_SMALL macro subject and thin forwarding
   wrappers to Rust inline bridges or external Rust codec globals.
3. Indirect helper calls across both the 149 original C++ test inputs (zero
   indirect references to production-header inlines) and all 169 translated
   Rust libaom units (RTCD function pointers, SIMD dispatch manifests, static
   function-pointer tables/values, and indirect call sites).
4. Scalar self-comparisons across all 36 scalar-reference C++ inputs (20
   registered + 16 zero-registration SIMD-only inputs) and the 10 SIMD-guarded
   test inputs that lexically reference scalar `_c` functions, verified against
   `tools/check_aom_oracles.py` and `crates/aom/golden/dsp.json`.

Static role closure never claims runtime execution coverage; live execution
evidence is verified separately via `--verify-live` or the `check_aom_*.py`
runners.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import sys

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from aom_inline_bridges import SUBJECTS as INLINE_BRIDGE_SUBJECTS  # noqa: E402
import check_aom_oracles  # noqa: E402
from review_aom_header_roles import FIXTURES, ORACLES, TIMERS  # noqa: E402
from review_aom_scalar_roles import REVIEW as SCALAR_REVIEW  # noqa: E402
from review_aom_scalar_roles import UNREGISTERED as SCALAR_UNREGISTERED  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
PROD_HEADER_DIRS = (
    'aom', 'aom_dsp', 'aom_mem', 'aom_ports',
    'aom_scale', 'aom_util', 'av1', 'common',
)

# Production-header inline functions that only expand under x86/x86_64
# preprocessor guards (`#if ARCH_X86 || ARCH_X86_64`), never on ARM64 macOS.
TARGET_GUARDED_HARNESS_INLINES = {
    'x86_simd_caps': {
        'declaration': 'aom_ports/x86.h',
        'sources': ['test/test_libaom.cc'],
        'role': 'native host CPU-capability harness helper',
        'rationale': 'Reads x86 SIMD flags in test_libaom.cc under #if ARCH_X86 || ARCH_X86_64 to filter GoogleTest SIMD suites.',
    },
    'x87_set_double_precision': {
        'declaration': 'aom_ports/x86.h',
        'sources': ['test/model_rd_test.cc'],
        'role': 'native host FPU-control harness helper',
        'rationale': 'Sets x87 double-precision mode in model_rd_test.cc under #if ARCH_X86 || ARCH_X86_64 around floating-point tests.',
    },
}

# System headers whose declarations share names with portability shims in
# upstream/aom/aom_util/aom_pthread.h (Win32 wrapper).
SYSTEM_HEADER_SHIM_NAMES = {'pthread_create', 'pthread_join'}

# Complete classification of every function-like production header macro
# invoked in the 149 selected C++ test inputs and 20 included test headers.
MACRO_ROLES = {
    'OD_DIVU_SMALL': {
        'category': 'rust_macro_subject',
        'header': 'aom_dsp/odintrin.h',
        'rust_target': 'port_aom_macro_OD_DIVU_SMALL',
        'rationale': 'Rust form in crates/aom/src/test_macros.rs behind port-macro-tests, verified against the original test in check_aom_macros.py.',
    },
    'aom_read': {
        'category': 'forwarding_to_rust_inline_bridge',
        'header': 'aom_dsp/bitreader.h',
        'rust_target': 'aom_read_',
        'rationale': 'Forwards directly to aom_read_, which is exported as port_aom_inline_aom_read_ behind port-test-bridges and verified in check_aom_inlines.py.',
    },
    'aom_read_primitive_refsubexpfin': {
        'category': 'forwarding_to_rust_codec_global',
        'header': 'aom_dsp/binary_codes_reader.h',
        'rust_target': 'aom_read_primitive_refsubexpfin_',
        'rationale': 'Forwards directly to external Rust codec global aom_read_primitive_refsubexpfin_.',
    },
    'aom_codec_enc_init': {
        'category': 'forwarding_to_rust_codec_global',
        'header': 'aom/aom_encoder.h',
        'rust_target': 'aom_codec_enc_init_ver',
        'rationale': 'ABI version-pinning wrapper forwarding directly to external Rust codec global aom_codec_enc_init_ver.',
    },
    'aom_codec_dec_init': {
        'category': 'forwarding_to_rust_codec_global',
        'header': 'aom/aom_decoder.h',
        'rust_target': 'aom_codec_dec_init_ver',
        'rationale': 'ABI version-pinning wrapper forwarding directly to external Rust codec global aom_codec_dec_init_ver.',
    },
    'AOM_CODEC_CONTROL_TYPECHECKED': {
        'category': 'forwarding_to_rust_codec_global',
        'header': 'aom/aom_codec.h',
        'rust_target': 'aom_codec_control',
        'rationale': 'Type-checked static control wrapper forwarding directly to external Rust codec global aom_codec_control.',
    },
    'ROUND_POWER_OF_TWO': {
        'category': 'native_oracle_arithmetic_macro',
        'header': 'aom_ports/mem.h',
        'rationale': 'Used solely inside native C++ reference expected-value arithmetic (wedge, SAD, variance); no standalone macro test exists.',
    },
    'ROUND_POWER_OF_TWO_SIGNED': {
        'category': 'native_oracle_arithmetic_macro',
        'header': 'aom_ports/mem.h',
        'rationale': 'Used solely inside native C++ reference expected-value arithmetic (variance, warp_filter_test_util); no standalone macro test exists.',
    },
    'ALIGN_POWER_OF_TWO': {
        'category': 'native_fixture_or_abi_macro',
        'header': 'aom_ports/mem.h',
        'rationale': 'Aligns fixture buffer strides in hiprec_convolve_test_util.cc.',
    },
    'AOMMAX': {
        'category': 'native_fixture_or_abi_macro',
        'header': 'aom_dsp/aom_dsp_common.h',
        'rationale': 'Generic maximum utility macro in test fixtures and C++ reference loops.',
    },
    'AOMMIN': {
        'category': 'native_fixture_or_abi_macro',
        'header': 'aom_dsp/aom_dsp_common.h',
        'rationale': 'Generic minimum utility macro in test fixtures and C++ reference loops.',
    },
    'AOM_CDF2': {
        'category': 'native_fixture_or_abi_macro',
        'header': 'aom_dsp/prob.h',
        'rationale': 'Static CDF fixture table literal initializer in test/mv_cost_test.cc.',
    },
    'AOM_CDF4': {
        'category': 'native_fixture_or_abi_macro',
        'header': 'aom_dsp/prob.h',
        'rationale': 'Static CDF fixture table literal initializer in test/mv_cost_test.cc.',
    },
    'AOM_CDF11': {
        'category': 'native_fixture_or_abi_macro',
        'header': 'aom_dsp/prob.h',
        'rationale': 'Static CDF fixture table literal initializer in test/mv_cost_test.cc.',
    },
    'ASAN_POISON_MEMORY_REGION': {
        'category': 'native_fixture_or_abi_macro',
        'header': 'aom_ports/sanitizer.h',
        'rationale': 'AddressSanitizer guard-region annotation in test fixture buffers.',
    },
    'ASAN_UNPOISON_MEMORY_REGION': {
        'category': 'native_fixture_or_abi_macro',
        'header': 'aom_ports/sanitizer.h',
        'rationale': 'AddressSanitizer guard-region annotation in test fixture buffers.',
    },
    'CONVERT_TO_BYTEPTR': {
        'category': 'native_fixture_or_abi_macro',
        'header': 'aom_ports/mem.h',
        'rationale': 'High-bit-depth pointer-tagging ABI conversion for test buffers.',
    },
    'CONVERT_TO_SHORTPTR': {
        'category': 'native_fixture_or_abi_macro',
        'header': 'aom_ports/mem.h',
        'rationale': 'High-bit-depth pointer-untagging ABI conversion for test buffers.',
    },
    'DECLARE_ALIGNED': {
        'category': 'native_fixture_or_abi_macro',
        'header': 'aom_ports/mem.h',
        'rationale': 'Alignment attribute declaration for test fixture buffers.',
    },
    'NELEMENTS': {
        'category': 'native_fixture_or_abi_macro',
        'header': 'aom_dsp/aom_dsp_common.h',
        'rationale': 'Compile-time array length helper in test fixtures.',
    },
    'UENUM1BYTE': {
        'category': 'native_fixture_or_abi_macro',
        'header': 'aom_ports/mem.h',
        'rationale': 'Enum storage-size ABI declaration in test/av1_txfm_test.h.',
    },
    'av1_zero': {
        'category': 'native_fixture_or_abi_macro',
        'header': 'av1/common/common.h',
        'rationale': 'Zero-initializes test fixture structs via memset.',
    },
    'getenv': {
        'category': 'native_fixture_or_abi_macro',
        'header': 'aom_ports/arm_cpudetect.h',
        'rationale': 'Standard C library getenv() in test harness; only matches arm_cpudetect.h WinRT #define getenv(x) NULL lexically.',
    },
}

# Zero-registration scalar files whose scalar `_c` functions are verified by
# deterministic SHA-256 golden hashes in `crates/aom/golden/dsp.json` (in
# addition to or instead of supplementary `PortScalar/` C-oracle suites).
ZERO_REG_DSP_GOLDEN_FAMILIES = {
    'test/cfl_test.cc': ['cfl/'],
    'test/hiprec_convolve_test_util.cc': ['restoration/wiener_convolve_'],
    'test/selfguided_filter_test.cc': ['restoration/apply_selfguided_'],
    'test/av1_k_means_test.cc': ['kmeans/'],
    'test/av1_nn_predict_test.cc': ['ml/nn_predict'],
    'test/av1_round_shift_array_test.cc': ['txfm/round_shift_array'],
    'test/disflow_test.cc': ['optical_flow/'],
    'test/encodetxb_test.cc': ['encodetxb/'],
    'test/horver_correlation_test.cc': ['rdopt/horver_correlation_full'],
    'test/model_rd_test.cc': ['model_rd/'],
    'test/sum_squares_test.cc': ['sum_squares/sse_hbd'],
}

# SIMD-guarded (`#if HAVE_<SIMD>`) test files that have zero generic scalar
# bindings in the preprocessed generic inventory, yet lexically mention `*_c`
# inside SIMD-only parameter blocks.
SIMD_GUARDED_SCALAR_SOURCES = {
    'test/cdef_test.cc': {'dsp_golden_prefixes': ['cdef/']},
    'test/lpf_test.cc': {'dsp_golden_prefixes': ['loopfilter/']},
    'test/temporal_filter_test.cc': {'dsp_golden_prefixes': []},
    'test/error_block_test.cc': {'dsp_golden_prefixes': ['error_block/']},
    'test/fdct4x4_test.cc': {'dsp_golden_prefixes': ['txfm/']},
    'test/masked_sad_test.cc': {'dsp_golden_prefixes': []},
    'test/masked_variance_test.cc': {'dsp_golden_prefixes': []},
    'test/obmc_sad_test.cc': {'dsp_golden_prefixes': []},
    'test/obmc_variance_test.cc': {'dsp_golden_prefixes': []},
    'test/sse_sum_test.cc': {'dsp_golden_prefixes': ['sum_squares/sum_sse_2d_i16']},
}

# `Some(name)`, also with a cast to a function type, and what surrounds it in a pattern.
SOME_NAME = re.compile(r'\bSome\(\s*([A-Za-z_]\w*)(?:\s*,?\s*\)|\s+as\s+(?:unsafe\s+)?extern)')
SOME_PATTERN_START = re.compile(r'\blet\s+$')
SOME_PATTERN_END = re.compile(r'\s*=>')


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    return sha256_bytes(path.read_bytes())


def strip_c_comments(text: str) -> str:
    """Remove C/C++ line and block comments while preserving line count."""
    pattern = re.compile(
        r'"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|//[^\n]*|/\*.*?\*/',
        re.S,
    )

    def replace(match: re.Match) -> str:
        token = match.group(0)
        if token.startswith('//'):
            return ''
        if token.startswith('/*'):
            return '\n' * token.count('\n')
        return token

    return pattern.sub(replace, text)


def collect_defined_rust_fns(libaom_dir: Path) -> set:
    """Collect every defined `extern "C-unwind" fn` across libaom Rust units."""
    defined = set()
    pattern = re.compile(
        r'(?m)^(?:pub(?:\([^)]*\))?\s+)?(?:unsafe\s+)?extern\s+"C-unwind"\s+fn\s+([A-Za-z_]\w*)\s*\('
    )
    for path in sorted(libaom_dir.rglob('*.rs')):
        defined.update(pattern.findall(path.read_text()))
    return defined


def scan_production_inlines(aom_root: Path) -> dict:
    """Find every `static [AOM_FORCE_]INLINE` / `static inline` declaration in production headers."""
    inlines = {}
    pattern = re.compile(
        r'\bstatic\s+(?:AOM_FORCE_INLINE|INLINE|inline)\b[^;{]*?\b([A-Za-z_]\w*)\s*\(',
        re.S,
    )
    keywords = {'if', 'for', 'while', 'switch', 'return', 'sizeof'}
    for dirname in PROD_HEADER_DIRS:
        base = aom_root / dirname
        if not base.exists():
            continue
        for header in sorted(base.rglob('*.h')):
            rel = header.relative_to(aom_root).as_posix()
            text = strip_c_comments(header.read_text(errors='ignore'))
            for match in pattern.finditer(text):
                name = match.group(1)
                if name not in keywords:
                    inlines.setdefault(name, set()).add(rel)
    return {name: sorted(paths) for name, paths in sorted(inlines.items())}


def scan_production_macros(aom_root: Path) -> dict:
    """Find every function-like `#define NAME(...)` macro in production headers."""
    macros = {}
    define_re = re.compile(r'^[ \t]*#[ \t]*define[ \t]+([A-Za-z_]\w*)\(')
    for dirname in PROD_HEADER_DIRS:
        base = aom_root / dirname
        if not base.exists():
            continue
        for header in sorted(base.rglob('*.h')):
            rel = header.relative_to(aom_root).as_posix()
            for lineno, line in enumerate(header.read_text(errors='ignore').splitlines(), 1):
                match = define_re.match(line)
                if match:
                    macros.setdefault(match.group(1), []).append(f'{rel}:{lineno}')
    return {name: sorted(locs) for name, locs in sorted(macros.items())}


def exports_function(rust_source: str, name: str) -> bool:
    """Whether a Rust file exports the C function `name` with exactly the two export attributes.

    Every line between the previous item and the signature must be one of these
    attributes, a blank line or a line comment, so a further attribute such as
    `cfg` is refused wherever it stands. Block comments are refused altogether,
    because they can hide a definition and may nest.
    """
    code = [line.split('//')[0].rstrip() for line in rust_source.splitlines()]
    code = [line for line in code if line]
    starts = [index for index, line in enumerate(code) if line.startswith(f'pub extern "C-unwind" fn {name}(')]
    if '/*' in rust_source or '#![' in rust_source or len(starts) != 1:
        return False
    # The previous item ends with `;` or `}`; everything after it belongs to this one.
    start = starts[0]
    first = start
    while first > 0 and not code[first - 1].endswith((';', '}')):
        first -= 1
    # Compared without white space: rustfmt breaks a long attribute into lines.
    expected = ('#[cfg_attr(feature = "c-abi", no_mangle)]'
                f'#[cfg_attr(not(feature = "c-abi"), export_name = "ferrisma_{name}")]')
    return re.sub(r'\s', '', ''.join(code[first:start])) == re.sub(r'\s', '', expected)


def local_function_definitions(stripped_cpp: str) -> set:
    """Identify function names defined directly inside a C++ test file."""
    defined = set()
    pattern = re.compile(
        r'(?m)^[ \t]*(?:static[ \t]+)?(?:inline[ \t]+)?(?:const[ \t]+)?'
        r'[A-Za-z_][\w:<>*&\s]{0,60}?\b([A-Za-z_]\w*)\s*\([^;{}]*\)\s*(?:const\s*)?\{'
    )
    keywords = {'if', 'for', 'while', 'switch', 'catch', 'namespace', 'TEST', 'TEST_F', 'TEST_P'}
    for match in pattern.finditer(stripped_cpp):
        name = match.group(1)
        if name not in keywords:
            defined.add(name)
    return defined


def audit_inline_roles(root: Path) -> dict:
    """Audit direct, included-header, template, and target-guarded inline roles."""
    aom_root = root / 'upstream/aom'
    originals = json.loads((root / 'provenance/aom-source.json').read_text())['files']
    inv_path = root / 'tests/ports/fixtures/aom-test-bindings-macos-release.json'
    inventory = json.loads(inv_path.read_text())
    inc_path = root / 'tests/ports/fixtures/aom-included-header-role-review.json'
    included = json.loads(inc_path.read_text())
    translation = json.loads((root / 'crates/aom/TRANSLATION.json').read_text())

    # 1. Verify every original input in the direct and included-header inventories.
    if inventory['original_test_inputs'] != 149 or included['original_test_compilation_inputs'] != 149:
        raise SystemExit('Unexpected original C++ test compilation input count')
    for src_entry in inventory['sources']:
        rel = src_entry['source']
        actual_hash = sha256_file(aom_root / rel)
        if actual_hash != src_entry['source_sha256'] or originals[rel] != actual_hash:
            raise SystemExit(f'Modified original direct-binding input: {rel}')
    for rel, expected in included['verified_original_inputs'].items():
        actual_hash = sha256_file(aom_root / rel)
        if actual_hash != expected or originals[rel] != expected:
            raise SystemExit(f'Modified original included-header input: {rel}')

    # 2. Verify all 12 optional Rust inline bridges in aom_inline_bridges.py,
    #    TRANSLATION.json, and crates/aom/src/libaom/.
    bridge_subjects = sorted({name for _, names in INLINE_BRIDGE_SUBJECTS.values() for name in names})
    manifest_bridges = sorted(entry['function'] for entry in translation['optional_inline_test_bridges'])
    if bridge_subjects != manifest_bridges:
        raise SystemExit(
            f'Inline bridge manifest drift: {sorted(set(bridge_subjects) ^ set(manifest_bridges))}'
        )
    emitted_exports = {}
    export_re = re.compile(
        r'#\[cfg\(feature = "port-test-bridges"\)\]\s*'
        r'(?:#\[no_mangle\]|#\[cfg_attr\(feature = "c-abi", no_mangle\)\]\s*#\[cfg_attr\(\s*not\(feature = "c-abi"\),\s*export_name = "ferrisma_\w+"\s*\)\])\s*'
        r'pub\s+(?:unsafe\s+)?extern\s+"C-unwind"\s+fn\s+(port_aom_inline_\w+)\('
    )
    for rs_path in sorted((root / 'crates/aom/src/libaom').rglob('*.rs')):
        for export_name in export_re.findall(rs_path.read_text()):
            emitted_exports[export_name] = rs_path.relative_to(root).as_posix()
    expected_exports = {f'port_aom_inline_{name}' for name in bridge_subjects}
    if set(emitted_exports) != expected_exports:
        raise SystemExit(
            f'Emitted port-test-bridges exports drift: {sorted(set(emitted_exports) ^ expected_exports)}'
        )

    # 3. Verify all 40 direct and 41 included-header inline functions and every site.
    direct_functions = set()
    direct_bindings = 0
    for src_entry in inventory['sources']:
        for binding in src_entry['direct_bindings']:
            if binding['kind'] == 'production header inline; role review required':
                direct_functions.add(binding['name'])
                direct_bindings += 1

    included_functions = set(included['functions'])
    expected_included = set(bridge_subjects) | set(FIXTURES) | set(ORACLES) | set(TIMERS) | {
        'clamp', 'av1_use_intra_edge_upsample',
    }
    if included_functions != expected_included:
        raise SystemExit(
            f'Included header function inventory changed: {sorted(included_functions ^ expected_included)}'
        )
    if not direct_functions < included_functions or (included_functions - direct_functions) != {'av1_use_intra_edge_upsample'}:
        raise SystemExit('Unexpected delta between direct and included-header inline inventories')

    included_sites = 0
    included_test_header_sites = []
    role_site_counts = {}
    for name, rec in sorted(included['functions'].items()):
        for site in rec['sites']:
            included_sites += 1
            role = site['reviewed_role']
            role_site_counts[role] = role_site_counts.get(role, 0) + 1
            if site['source'].endswith('.h'):
                included_test_header_sites.append({
                    'function': name,
                    'source': site['source'],
                    'line': site['line'],
                    'reviewed_role': role,
                })

    # 4. Scan ALL 149 .cc + 20 verified test/*.h files against ALL static inline
    #    functions declared across upstream/aom production headers to prove zero
    #    unreviewed production-header inline calls or indirect address-of uses.
    prod_inlines = scan_production_inlines(aom_root)
    verified_test_headers = sorted(
        rel for rel in included['verified_original_inputs']
        if rel.startswith('test/') and rel.endswith('.h')
    )
    scope_paths = [src['source'] for src in inventory['sources']] + verified_test_headers

    unreviewed_calls = {}
    observed_guarded = {}
    indirect_inline_refs = []
    gtest_macro_re = re.compile(r'\bTEST(?:_F|_P)?\s*\(\s*\w+\s*,\s*(\w+)\s*\)')

    for rel in scope_paths:
        stripped = strip_c_comments((aom_root / rel).read_text(errors='ignore'))
        locals_in_file = local_function_definitions(stripped)
        # Direct call lexical scan against all production inlines.
        for match in re.finditer(r'\b([A-Za-z_]\w*)\s*\(', stripped):
            name = match.group(1)
            if name not in prod_inlines or name in included_functions:
                continue
            if name in locals_in_file or name in SYSTEM_HEADER_SHIM_NAMES:
                continue
            # Single-character parameter names from NEON helper macros (h, n) or
            # macro template parameter `name` are not production inline calls.
            if len(name) <= 1 or name == 'name':
                continue
            if name in TARGET_GUARDED_HARNESS_INLINES:
                observed_guarded.setdefault(name, set()).add(rel)
            else:
                unreviewed_calls.setdefault(name, set()).add(rel)

        # Indirect / address-of scan for all 41 reviewed production inlines.
        for lineno, line in enumerate(stripped.splitlines(), 1):
            gtest_names = set(gtest_macro_re.findall(line))
            for name in included_functions:
                if name in gtest_names:
                    continue
                if re.search(r'(?:&|<|,|\()\s*' + re.escape(name) + r'\b(?!\s*\()', line):
                    indirect_inline_refs.append({'source': rel, 'line': lineno, 'function': name})

    if unreviewed_calls:
        raise SystemExit(
            'Unreviewed production-header inline calls discovered: '
            + json.dumps({k: sorted(v) for k, v in sorted(unreviewed_calls.items())})
        )
    if indirect_inline_refs:
        raise SystemExit(
            f'Unexpected indirect/address-of references to production-header inlines: {indirect_inline_refs}'
        )
    expected_guarded = {k: set(v['sources']) for k, v in TARGET_GUARDED_HARNESS_INLINES.items()}
    if observed_guarded != expected_guarded:
        raise SystemExit(
            f'Target-guarded harness inline inventory changed: {observed_guarded} != {expected_guarded}'
        )

    return {
        'original_test_cc_inputs': len(inventory['sources']),
        'verified_included_test_headers': len(verified_test_headers),
        'production_header_inline_definitions_scanned': len(prod_inlines),
        'direct_inline_functions': len(direct_functions),
        'direct_inline_bindings': direct_bindings,
        'included_template_and_header_inline_functions': len(included_functions),
        'included_template_and_header_static_sites': included_sites,
        'included_test_header_sites': included_test_header_sites,
        'included_additional_function': 'av1_use_intra_edge_upsample',
        'rust_inline_bridge_subjects': len(bridge_subjects),
        'rust_inline_bridge_exports_verified_in_libaom': len(emitted_exports),
        'target_guarded_harness_inlines': {
            name: {**meta, 'observed_sources': sorted(observed_guarded[name])}
            for name, meta in sorted(TARGET_GUARDED_HARNESS_INLINES.items())
        },
        'indirect_references_to_production_inlines': len(indirect_inline_refs),
        'unreviewed_production_inlines': 0,
        'static_site_role_counts': dict(sorted(role_site_counts.items())),
    }


def audit_macro_subjects(root: Path, defined_rust_fns: set) -> dict:
    """Audit all function-like production header macros invoked in the test scope."""
    aom_root = root / 'upstream/aom'
    originals = json.loads((root / 'provenance/aom-source.json').read_text())['files']
    inventory = json.loads((root / 'tests/ports/fixtures/aom-test-bindings-macos-release.json').read_text())
    included = json.loads((root / 'tests/ports/fixtures/aom-included-header-role-review.json').read_text())

    prod_macros = scan_production_macros(aom_root)
    verified_test_headers = sorted(
        rel for rel in included['verified_original_inputs']
        if rel.startswith('test/') and rel.endswith('.h')
    )
    scope_paths = [src['source'] for src in inventory['sources']] + verified_test_headers

    invoked = {}
    for rel in scope_paths:
        stripped = strip_c_comments((aom_root / rel).read_text(errors='ignore'))
        for match in re.finditer(r'\b([A-Za-z_]\w*)\s*\(', stripped):
            name = match.group(1)
            if name in prod_macros:
                invoked.setdefault(name, set()).add(rel)

    unknown = sorted(set(invoked) - set(MACRO_ROLES))
    stale = sorted(set(MACRO_ROLES) - set(invoked))
    if unknown or stale:
        raise SystemExit(
            f'Production macro inventory changed: unknown={unknown}, stale={stale}'
        )

    # Verify forwarding targets exist in Rust libaom (or reviewed inline bridges).
    inline_bridge_names = {name for _, names in INLINE_BRIDGE_SUBJECTS.values() for name in names}
    category_counts = {}
    classified = {}
    for name in sorted(invoked):
        meta = MACRO_ROLES[name]
        category = meta['category']
        category_counts[category] = category_counts.get(category, 0) + 1
        target = meta.get('rust_target')
        if category == 'forwarding_to_rust_codec_global' and target not in defined_rust_fns:
            raise SystemExit(f'Macro forwarding target missing in Rust libaom: {name} -> {target}')
        if category == 'forwarding_to_rust_inline_bridge' and target not in inline_bridge_names:
            raise SystemExit(f'Macro forwarding target missing in inline bridges: {name} -> {target}')
        classified[name] = {
            'category': category,
            'header': meta['header'],
            'invoking_files': sorted(invoked[name]),
            'invoking_file_count': len(invoked[name]),
            **({'rust_target': target} if target else {}),
            'rationale': meta['rationale'],
        }

    # The Rust form of each macro subject is defined, and its original header
    # is the pinned one.
    subject_source = (root / 'crates/aom/src/test_macros.rs').read_text()
    for name, meta in classified.items():
        if meta['category'] != 'rust_macro_subject':
            continue
        if not exports_function(subject_source, meta['rust_target']):
            raise SystemExit(f'Macro subject missing in Rust: {name} -> {meta["rust_target"]}')
        if sha256_file(aom_root / meta['header']) != originals[meta['header']]:
            raise SystemExit(f'Original macro header digest mismatch: {meta["header"]}')

    return {
        'production_function_like_macros_scanned': len(prod_macros),
        'invoked_production_macros': len(invoked),
        'unclassified_production_macros': 0,
        'category_counts': dict(sorted(category_counts.items())),
        'macros': classified,
    }


def parse_rtcd_perl_manifest(path: Path) -> set:
    match = re.search(r'qw/(.*?)/', path.read_text(), re.S)
    if not match:
        raise SystemExit(f'Could not parse RTCD manifest: {path}')
    return set(match.group(1).split())


def callback_targets(text: str, defined_rust_fns: set, rel: str) -> set:
    """The functions a unit stores in function pointers; a name that is no libaom function fails."""
    targets = set()
    for match in SOME_NAME.finditer(text):
        # `Some(value) =>` and `let Some(routine) =` bind a name instead of using one.
        if SOME_PATTERN_END.match(text, match.end()) or SOME_PATTERN_START.search(text, 0, match.start()):
            continue
        if match[1] not in defined_rust_fns:
            raise SystemExit(f'Non-RTCD indirect function target not defined in libaom Rust: {rel}: {match[1]}')
        targets.add(match[1])
    return targets


def audit_indirect_calls(root: Path, defined_rust_fns: set) -> dict:
    """Audit RTCD globals, dispatch tables, and indirect calls across all 169 libaom source files."""
    aom_crate = root / 'crates/aom'
    libaom_dir = aom_crate / 'src/libaom'
    inventory = json.loads((root / 'tests/ports/fixtures/aom-test-bindings-macos-release.json').read_text())

    # 1. Audit RTCD global function pointers and setup_rtcd_internal targets.
    rtcd_files = [
        'aom_dsp/aom_dsp_rtcd.rs',
        'aom_scale/aom_scale_rtcd.rs',
        'av1/common/av1_rtcd.rs',
    ]
    arm64_expected = {f'{name}_neon' for name in parse_rtcd_perl_manifest(aom_crate / 'rtcd/arm64.pl')}
    x86_expected = parse_rtcd_perl_manifest(aom_crate / 'rtcd/x86_64.pl')

    rtcd_summary = {}
    total_rtcd_ptrs = 0
    total_scalar_targets = set()
    simd_targets_by_arch = {'aarch64': set(), 'x86_64': set()}

    ptr_re = re.compile(
        r'(?:(?P<cfg>#\[cfg\(target_arch = "(?P<arch>aarch64|x86_64)"\)\])\s*)?'
        r'(?:#\[no_mangle\]|#\[cfg_attr\(feature = "c-abi", no_mangle\)\]\s*#\[cfg_attr\(\s*not\(feature = "c-abi"\),\s*export_name = "ferrisma_\w+"\s*\)\])\s*'
        r'pub\s+static\s+mut\s+(?P<name>\w+)\s*:\s*Option<\s*unsafe\s+extern'
    )
    assign_re = re.compile(r'(?m)^\s+([A-Za-z_]\w*)\s*=\s*Some\(\s*([A-Za-z_]\w*)\s*\);')

    for rel in rtcd_files:
        text = (libaom_dir / rel).read_text()
        ptrs_by_arch = {'aarch64': set(), 'x86_64': set()}
        all_ptrs = set()
        for match in ptr_re.finditer(text):
            name = match.group('name')
            arch_only = match.group('arch')
            all_ptrs.add(name)
            if arch_only:
                ptrs_by_arch[arch_only].add(name)
            else:
                ptrs_by_arch['aarch64'].add(name)
                ptrs_by_arch['x86_64'].add(name)
        total_rtcd_ptrs += len(all_ptrs)
        if not all_ptrs:
            rtcd_summary[rel] = {
                'rtcd_pointers_total': 0,
                'rtcd_pointers_aarch64': 0,
                'rtcd_pointers_x86_64': 0,
                'scalar_defaults': 0,
            }
            continue
        scalar_for_file = set()
        for arch in ('aarch64', 'x86_64'):
            block_match = re.search(
                rf'#\[cfg\(target_arch = "{arch}"\)\]\nunsafe extern "C-unwind" fn setup_rtcd_internal\(\) \{{(.*?)\n\}}',
                text,
                re.S,
            )
            if not block_match:
                raise SystemExit(f'Missing {arch} setup_rtcd_internal in {rel}')
            arch_assigned = set()
            for ptr_name, fn_name in assign_re.findall(block_match.group(1)):
                arch_assigned.add(ptr_name)
                if fn_name.endswith('_c'):
                    scalar_for_file.add(fn_name)
                    total_scalar_targets.add(fn_name)
                    if fn_name not in defined_rust_fns:
                        raise SystemExit(f'RTCD scalar target missing in libaom Rust: {rel}: {fn_name}')
                else:
                    simd_targets_by_arch[arch].add(fn_name)
            if arch_assigned != ptrs_by_arch[arch]:
                raise SystemExit(
                    f'RTCD pointers unassigned for {arch} in {rel}: {sorted(ptrs_by_arch[arch] ^ arch_assigned)}'
                )
        rtcd_summary[rel] = {
            'rtcd_pointers_total': len(all_ptrs),
            'rtcd_pointers_aarch64': len(ptrs_by_arch['aarch64']),
            'rtcd_pointers_x86_64': len(ptrs_by_arch['x86_64']),
            'scalar_defaults': len(scalar_for_file),
        }

    if simd_targets_by_arch['aarch64'] != arm64_expected:
        raise SystemExit(
            'aarch64 RTCD SIMD dispatch targets drift from rtcd/arm64.pl: '
            + str(sorted(simd_targets_by_arch['aarch64'] ^ arm64_expected))
        )
    if simd_targets_by_arch['x86_64'] != x86_expected:
        raise SystemExit(
            'x86_64 RTCD SIMD dispatch targets drift from rtcd/x86_64.pl: '
            + str(sorted(simd_targets_by_arch['x86_64'] ^ x86_expected))
        )

    # 2. Audit all non-RTCD `Some(function)` targets (each is a libaom function; the
    #    compiler requires that it has the type of its pointer) and every
    #    `.expect("non-null function pointer")` indirect call site across all 169 source files.
    rtcd_set = set(rtcd_files)
    non_rtcd_targets = set()
    indirect_calls_by_unit = {}
    rtcd_indirect_calls = 0
    internal_indirect_calls = 0
    all_units = sorted(libaom_dir.rglob('*.rs'))

    call_re = re.compile(r'\.expect\(\s*"non-null function pointer",?\s*\)')
    rtcd_pointer_names = {name.removesuffix('_c') for name in total_scalar_targets}

    for rs_path in all_units:
        rel = rs_path.relative_to(libaom_dir).as_posix()
        text = rs_path.read_text()
        if rel not in rtcd_set:
            non_rtcd_targets |= callback_targets(text, defined_rust_fns, rel)
        # Count every indirect call site and classify RTCD-global vs table/callback.
        matches = list(call_re.finditer(text))
        if len(matches) != text.count('non-null function pointer'):
            raise SystemExit(f'Unparsed indirect call site in {rel}')
        if matches:
            indirect_calls_by_unit[rel] = len(matches)
            for match in matches:
                prefix = text[max(0, match.start() - 120):match.start()].rstrip()
                # Check if the receiver ends with an RTCD global identifier
                # (e.g., `av1_apply_selfguided_restoration.expect(...)` or `(aom_highbd_sse).expect(...)`).
                ident_match = re.search(r'([A-Za-z_]\w*)\)?\s*$', prefix)
                if ident_match and ident_match.group(1) in rtcd_pointer_names and not prefix.rstrip(')').endswith('.' + ident_match.group(1)):
                    rtcd_indirect_calls += 1
                else:
                    internal_indirect_calls += 1

    # 3. Count external original codec global bindings in the 149 C++ test inputs.
    test_external_bindings = sum(
        1
        for src in inventory['sources']
        for b in src['direct_bindings']
        if b['kind'] == 'external original codec global'
    )

    return {
        'translated_libaom_units_audited': len(all_units),
        'rtcd_function_pointers': total_rtcd_ptrs,
        'rtcd_units': rtcd_summary,
        'rtcd_scalar_default_targets_verified': len(total_scalar_targets),
        'rtcd_aarch64_neon_targets_verified': len(simd_targets_by_arch['aarch64']),
        'rtcd_x86_64_simd_targets_verified': len(simd_targets_by_arch['x86_64']),
        'non_rtcd_function_pointer_targets_verified': len(non_rtcd_targets),
        'unresolved_indirect_codec_targets': 0,
        'rust_indirect_call_sites_total': sum(indirect_calls_by_unit.values()),
        'rust_indirect_call_units': len(indirect_calls_by_unit),
        'rust_indirect_calls_rtcd_dispatch': rtcd_indirect_calls,
        'rust_indirect_calls_table_or_callback': internal_indirect_calls,
        'test_external_codec_global_bindings': test_external_bindings,
    }


def audit_scalar_self_comparisons(root: Path, defined_rust_fns: set) -> dict:
    """Audit all 36 scalar-reference C++ inputs and 10 SIMD-guarded `_c` inputs."""
    aom_root = root / 'upstream/aom'
    originals = json.loads((root / 'provenance/aom-source.json').read_text())['files']
    inventory = json.loads((root / 'tests/ports/fixtures/aom-test-bindings-macos-release.json').read_text())
    scalar_review = json.loads((root / 'tests/ports/fixtures/aom-scalar-role-review.json').read_text())
    dsp_golden = json.loads((root / 'crates/aom/golden/dsp.json').read_text())['cases']

    # 1. Verify every oracle suite in check_aom_oracles.py against upstream sources
    #    and defined Rust symbols.
    suites_by_source = {}
    oracle_subjects_all = set()
    original_oracle_cases = 0
    supplementary_oracle_cases = 0
    for suite_name, suite in sorted(check_aom_oracles.SUITES.items()):
        src = suite['source']
        if src not in originals:
            raise SystemExit(f'Oracle suite references unknown source: {suite_name}: {src}')
        for subject in suite['subjects']:
            if subject not in defined_rust_fns:
                raise SystemExit(f'Oracle suite subject missing in Rust libaom: {suite_name}: {subject}')
            oracle_subjects_all.add(subject)
        suites_by_source.setdefault(src, []).append(suite_name)
        if suite.get('subject_source'):
            suites_by_source.setdefault(suite['subject_source'], []).append(suite_name)
        if suite.get('supplementary'):
            supplementary_oracle_cases += suite['cases']
        else:
            original_oracle_cases += suite['cases']

    # 2. Verify all 36 sources in aom-scalar-role-review.json.
    by_src = {s['source']: s for s in inventory['sources']}
    reviewed_sources = {entry['source'] for entry in scalar_review['sources']}
    inv_scalar_sources = {
        s['source']
        for s in inventory['sources']
        if any(
            b['kind'] == 'external original codec global' and b['name'].endswith('_c')
            for b in s['direct_bindings']
        )
    }
    if reviewed_sources != inv_scalar_sources:
        raise SystemExit(
            f'Scalar review source set drifted: {sorted(reviewed_sources ^ inv_scalar_sources)}'
        )

    registered_entries = []
    zero_reg_entries = []
    uncovered_zero_reg = []

    for entry in scalar_review['sources']:
        src = entry['source']
        short = Path(src).name
        actual_hash = sha256_file(aom_root / src)
        if actual_hash != entry['source_sha256'] or originals[src] != actual_hash:
            raise SystemExit(f'Modified original scalar-reference input: {src}')
        c_syms = sorted(
            b['name']
            for b in by_src[src]['direct_bindings']
            if b['kind'] == 'external original codec global' and b['name'].endswith('_c')
        )
        oracle_suites = sorted(suites_by_source.get(src, []))
        golden_prefixes = ZERO_REG_DSP_GOLDEN_FAMILIES.get(src, [])
        golden_matches = sorted(
            case for case in dsp_golden
            if any(case.startswith(prefix) for prefix in golden_prefixes)
        )

        if short in SCALAR_UNREGISTERED:
            if entry['original_registrations'] != 0:
                raise SystemExit(f'Zero-registration scalar source now has original cases: {src}')
            if not oracle_suites and not golden_matches:
                uncovered_zero_reg.append(src)
            zero_reg_entries.append({
                'source': src,
                'scalar_symbols': c_syms,
                'oracle_suites': oracle_suites,
                'dsp_golden_cases': len(golden_matches),
                'coverage': (
                    'isolated_c_oracle_and_dsp_golden'
                    if oracle_suites and golden_matches
                    else 'isolated_c_oracle'
                    if oracle_suites
                    else 'dsp_golden'
                ),
            })
        elif short in SCALAR_REVIEW:
            registered_entries.append({
                'source': src,
                'original_registrations': entry['original_registrations'],
                'original_active_registrations': entry['original_active_registrations'],
                'oracle_suites': oracle_suites,
                'strategy': (
                    'isolated_c_oracle_and_cpp_reference'
                    if oracle_suites
                    else 'independent_cpp_reference_or_fixed_golden'
                ),
            })
        else:
            raise SystemExit(f'Unclassified scalar source: {src}')

    if uncovered_zero_reg:
        raise SystemExit(f'Zero-registration scalar sources lack oracle/golden coverage: {uncovered_zero_reg}')

    # 3. Verify all remaining test files in the 149 that lexically mention `*_c`
    #    are strictly `#if HAVE_<SIMD>`-guarded (zero generic `_c` bindings).
    lexical_c_re = re.compile(r'\b(?:aom|av1|cfl|cdef)_[A-Za-z0-9_]+_c\b')
    observed_simd_guarded = set()
    for src_entry in inventory['sources']:
        src = src_entry['source']
        if src in reviewed_sources:
            continue
        stripped = strip_c_comments((aom_root / src).read_text(errors='ignore'))
        if lexical_c_re.search(stripped):
            observed_simd_guarded.add(src)
    if observed_simd_guarded != set(SIMD_GUARDED_SCALAR_SOURCES):
        raise SystemExit(
            'SIMD-guarded lexical *_c source set changed: '
            + str(sorted(observed_simd_guarded ^ set(SIMD_GUARDED_SCALAR_SOURCES)))
        )

    # Confirm avg-quad and warp-affine-highbd are present so zero self-comparisons remain.
    if 'avg-quad' not in check_aom_oracles.SUITES:
        raise SystemExit('Missing avg-quad isolated C oracle suite for avg_test.cc expected_c')
    if 'warp-affine-highbd' not in check_aom_oracles.SUITES:
        raise SystemExit('Missing warp-affine-highbd isolated C oracle suite')

    return {
        'scalar_reference_sources_total': len(reviewed_sources),
        'registered_scalar_sources': len(registered_entries),
        'zero_registration_scalar_sources': len(zero_reg_entries),
        'zero_registration_sources_with_oracle_or_golden': len(zero_reg_entries),
        'simd_guarded_lexical_scalar_sources': len(observed_simd_guarded),
        'unreviewed_scalar_self_comparisons': 0,
        'check_aom_oracles_suites_total': len(check_aom_oracles.SUITES),
        'check_aom_oracles_distinct_subjects': len(oracle_subjects_all),
        'check_aom_oracles_original_cases': original_oracle_cases,
        'check_aom_oracles_supplementary_cases': supplementary_oracle_cases,
        'dsp_golden_cases_total': len(dsp_golden),
        'registered_sources': registered_entries,
        'zero_registration_sources': zero_reg_entries,
    }


def build_audit_report(root: Path = ROOT) -> dict:
    defined_rust_fns = collect_defined_rust_fns(root / 'crates/aom/src/libaom')
    inline_audit = audit_inline_roles(root)
    macro_audit = audit_macro_subjects(root, defined_rust_fns)
    indirect_audit = audit_indirect_calls(root, defined_rust_fns)
    scalar_audit = audit_scalar_self_comparisons(root, defined_rust_fns)

    return {
        'scope': (
            'Complete static correspondence audit of AOM inline header roles, '
            'included test headers/templates, production macro subjects, indirect '
            'helper calls across all 169 Rust libaom source files, and scalar comparisons '
            'across all 149 selected C++ test compilation inputs (issue #147)'
        ),
        'target': 'aarch64-apple-darwin',
        'profile': 'release',
        'direct_header_role_review_complete': True,
        'complete_included_template_and_indirect_role_review': True,
        'execution_coverage_claimed_by_this_review': False,
        'provenance_manifest_sha256': sha256_file(root / 'provenance/aom-source.json'),
        'translation_manifest_sha256': sha256_file(root / 'crates/aom/TRANSLATION.json'),
        'dsp_golden_sha256': sha256_file(root / 'crates/aom/golden/dsp.json'),
        'inline_and_template_roles': inline_audit,
        'macro_subjects': macro_audit,
        'indirect_helper_calls': indirect_audit,
        'scalar_self_comparisons': scalar_audit,
    }


def verify_live_summaries(root: Path) -> dict:
    """Verify local live C-vs-Rust execution summaries produced on this host."""
    verified = {}
    inlines_summary = root / 'build/aom-inlines-release/summary.json'
    if inlines_summary.exists():
        data = json.loads(inlines_summary.read_text())
        if data.get('executed_original_cases') != 14 or not data.get('original_inline_subjects_execute_rust'):
            raise SystemExit('Unexpected live inline summary')
        verified['inlines'] = {
            'executed_original_cases': data['executed_original_cases'],
            'optional_rust_bridge_exports': data['optional_rust_bridge_exports'],
        }
    macros_summary = root / 'build/aom-macro-tests-release/summary.json'
    if macros_summary.exists():
        data = json.loads(macros_summary.read_text())
        if data.get('executed_original_cases') != 2:
            raise SystemExit('Unexpected live macro summary')
        verified['macros'] = {
            'executed_original_cases': data['executed_original_cases'],
            'rust_macro_subject': data['rust_macro_subject'],
        }
    oracles = {}
    for suite_name, suite in sorted(check_aom_oracles.SUITES.items()):
        suffix = '' if suite_name == 'convolution' else '-' + suite_name
        path = root / f'build/aom-oracles-release{suffix}/summary.json'
        if path.exists():
            data = json.loads(path.read_text())
            count = data['executed_supplementary_cases'] if suite.get('supplementary') else data['executed_original_cases']
            if count != suite['cases']:
                raise SystemExit(f'Live oracle case count mismatch for {suite_name}: {count} != {suite["cases"]}')
            oracles[suite_name] = count
    if oracles:
        verified['oracles'] = oracles
    return verified


def check_fixture_and_doc_sync(root: Path) -> None:
    pairs = [
        'aom-header-role-review.json',
        'aom-included-header-role-review.json',
        'aom-scalar-role-review.json',
        'aom-header-role-audit.json',
    ]
    for name in pairs:
        fixture = root / 'tests/ports/fixtures' / name
        doc = root / 'docs' / name
        if fixture.read_text() != doc.read_text():
            raise SystemExit(f'Fixture and docs copy differ: {name}')


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true', help='Verify committed audit JSON matches live sources')
    parser.add_argument('--write', action='store_true', help='Write updated audit JSON to fixtures/ and docs/')
    parser.add_argument('--verify-live', action='store_true', help='Also verify local live C-vs-Rust run summaries')
    args = parser.parse_args()

    report = build_audit_report(ROOT)
    text = json.dumps(report, indent=2) + '\n'
    fixture_path = ROOT / 'tests/ports/fixtures/aom-header-role-audit.json'
    doc_path = ROOT / 'docs/aom-header-role-audit.json'

    if args.write:
        fixture_path.write_text(text)
        doc_path.write_text(text)
    elif args.check:
        for path in (fixture_path, doc_path):
            if not path.exists() or path.read_text() != text:
                raise SystemExit(f'AOM header-role audit record is stale: {path.relative_to(ROOT)}')
        check_fixture_and_doc_sync(ROOT)

    inline = report['inline_and_template_roles']
    macros = report['macro_subjects']
    indirect = report['indirect_helper_calls']
    scalar = report['scalar_self_comparisons']
    print(
        f'Audited AOM roles: {inline["included_template_and_header_inline_functions"]} inline functions '
        f'({inline["included_template_and_header_static_sites"]} sites, {inline["rust_inline_bridge_subjects"]} Rust bridges, '
        f'{inline["unreviewed_production_inlines"]} unreviewed), '
        f'{macros["invoked_production_macros"]} production macros ({macros["unclassified_production_macros"]} unclassified), '
        f'{indirect["rtcd_function_pointers"]} RTCD pointers + '
        f'{indirect["non_rtcd_function_pointer_targets_verified"]} non-RTCD fn-ptr targets '
        f'({indirect["rust_indirect_call_sites_total"]} indirect call sites, '
        f'{indirect["unresolved_indirect_codec_targets"]} unresolved), '
        f'{scalar["scalar_reference_sources_total"]} scalar-reference sources + '
        f'{scalar["simd_guarded_lexical_scalar_sources"]} SIMD-guarded sources '
        f'({scalar["check_aom_oracles_suites_total"]} oracle suites, '
        f'{scalar["unreviewed_scalar_self_comparisons"]} unreviewed self-comparisons)'
    )
    if args.verify_live:
        live = verify_live_summaries(ROOT)
        print('Verified live summaries:', json.dumps(live, sort_keys=True))


if __name__ == '__main__':
    main()
