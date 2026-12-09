#!/usr/bin/env python3
"""Verify and record C-confirmed per-function SHA-256 goldens for AOM DSP roles.

Implements the per-function golden confirmation workflow of libavif-rs ADR 0059
and engine ADR-0041 (issue #131):

1. Uses (or builds with `--build-reference`) the pinned portable non-contracting
   C reference `build/aom-native-release/libaom.a` (`AOM_TARGET_CPU=generic`,
   `-ffp-contract=off`, `CONFIG_TUNE_VMAF=0`).
2. Isolates every original C global under `port_aom_reference_` via
   `tools/aom_reference.py` (`llvm-objcopy --redefine-syms`, LLVM 16.0.6).
3. Stages a temporary copy of `crates/aom/tests/dsp_golden.rs` and its
   submodules where every `extern "C-unwind"` DSP declaration is bound via
   `#[link_name = "port_aom_reference_<symbol>"]` to the isolated C reference
   archive, compiles it with `rustc`, and audits the linker map to prove every
   scalar subject resolves strictly inside `libaom-reference.a`.
4. Runs both the C-bound harness and the native Rust `ferrisma-libaom`
   `dsp_golden` test (`--release`) on identical seeded `ACMRandom(0xbaba)`
   inputs and requires 100% bit-for-bit SHA-256 agreement across every case.
5. Audits that every independent C-oracle suite and subject in
   `tools/check_aom_oracles.py` is covered by `crates/aom/tests/dsp_golden/`.
6. In `--check` mode (default), verifies `crates/aom/golden/dsp.json` matches
   both the C reference and the Rust port. In `--write` mode, writes
   `crates/aom/golden/dsp.json` with complete ADR 0059 provenance metadata
   only after 100% C-vs-Rust agreement is established.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
REPO_ROOT = ROOT.parents[1]
sys.path.insert(0, str(Path(__file__).resolve().parent))

import aom_reference  # noqa: E402
import check_aom_oracles  # noqa: E402
from check_aom_linkage import consumer_owners  # noqa: E402

GOLDEN_PATH = ROOT / 'crates/aom/golden/dsp.json'
TESTS_DIR = ROOT / 'crates/aom/tests'
SIMD_DIR = TESTS_DIR / 'simd'
DSP_GOLDEN_DIR = TESTS_DIR / 'dsp_golden'

SCHEMA_VERSION = 1
CHECK_DESCRIPTION = 'Per-function SHA-256 golden hashes for AOM DSP roles (ADR 0059, issue #131)'
SEED_GENERATOR_DESCRIPTION = (
    'ACMRandom (glibc LCG matching upstream/aom/test/acm_random.h), '
    'deterministic seed 0xbaba, little-endian output serialization'
)
FLOATING_POINT_DESCRIPTION = (
    'Rust default non-contracting IEEE-754 code generation (ADR 0021, ADR 0024); '
    'floating-point SIMD kernels with vector reduction order differing from _c are '
    'checked against _c within upstream test tolerances'
)


def ensure_llvm_prefix():
    """Auto-detect Homebrew LLVM 16 on macOS when LIBAVIF_RS_LLVM_PREFIX is unset."""
    if sys.platform == 'darwin' and not os.environ.get('LIBAVIF_RS_LLVM_PREFIX'):
        homebrew_llvm16 = Path('/opt/homebrew/opt/llvm@16')
        if (homebrew_llvm16 / 'bin/llvm-objcopy').is_file():
            os.environ['LIBAVIF_RS_LLVM_PREFIX'] = str(homebrew_llvm16)


def host_profile_name():
    os_name = 'macos' if sys.platform == 'darwin' else 'linux'
    arch = {'arm64': 'aarch64', 'aarch64': 'aarch64', 'x86_64': 'x86_64', 'AMD64': 'x86_64'}[
        platform.machine()
    ]
    return f'{os_name}-{arch}-release'


def audit_oracle_coverage():
    """Verify every independent C-oracle suite and subject is exercised in tests/dsp_golden."""
    sources = [TESTS_DIR / 'dsp_golden.rs'] + sorted(DSP_GOLDEN_DIR.glob('*.rs'))
    combined = '\n'.join(p.read_text() for p in sources)
    missing = []
    total_subjects = 0
    for suite_name, suite in check_aom_oracles.SUITES.items():
        for subj in suite['subjects']:
            total_subjects += 1
            if subj not in combined:
                missing.append(f'{suite_name}:{subj}')
    if missing:
        raise SystemExit(
            f'Missing {len(missing)} C-oracle subject(s) in tests/dsp_golden: '
            + ', '.join(missing)
        )
    return len(check_aom_oracles.SUITES), total_subjects


def rewrite_extern_blocks_for_c_reference(source_text, reference_symbols):
    """Bind every `extern "C-unwind"` fn declaration to `port_aom_reference_<name>`."""
    bound = set()
    missing = set()

    def rewrite_block(block_match):
        body = block_match.group(1)

        def rewrite_fn(fn_match):
            indent, fn_name = fn_match.group(1), fn_match.group(2)
            if fn_name not in reference_symbols:
                missing.add(fn_name)
                return fn_match.group(0)
            bound.add(fn_name)
            return f'{indent}#[link_name = "{aom_reference.PREFIX}{fn_name}"]\n{indent}fn {fn_name}('

        new_body = re.sub(r'([ \t]*)fn\s+([A-Za-z0-9_]+)\s*\(', rewrite_fn, body)
        return f'extern "C-unwind" {{{new_body}}}'

    rewritten = re.sub(
        r'extern\s+"C-unwind"\s*\{([^}]*)\}',
        rewrite_block,
        source_text,
        flags=re.S,
    )
    if missing:
        raise SystemExit(
            'Extern DSP functions missing from isolated C reference archive: '
            + ', '.join(sorted(missing))
        )
    return rewritten, bound


def build_rust_aom_rlib():
    """Build `ferrisma-libaom` in release mode and return its `.rlib`, `.rmeta`, and dep dirs."""
    proc = subprocess.run(
        [
            'cargo',
            'build',
            '--locked',
            '--release',
            '-p',
            'ferrisma-libaom',
            '--message-format=json',
        ],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
        check=True,
    )
    rlib = None
    rmeta = None
    dep_dirs = []
    for line in proc.stdout.splitlines():
        if not line.startswith('{'):
            continue
        msg = json.loads(line)
        if msg.get('reason') != 'compiler-artifact':
            continue
        is_aom = msg.get('target', {}).get('name') == 'aom'
        for fn in msg.get('filenames', []):
            path = Path(fn)
            if path.parent not in dep_dirs:
                dep_dirs.append(path.parent)
            if is_aom and path.suffix == '.rlib':
                rlib = path
            elif is_aom and path.suffix == '.rmeta':
                rmeta = path
    if not rlib or not rlib.is_file():
        raise SystemExit('Could not locate compiled release libaom.rlib from cargo output')
    # When Cargo uses separated build-dir layouts, `target/release/libaom.rlib` may be
    # a metadata stub whose full `.rmeta` lives under `target/release/build/ferrisma-libaom/.../out/`.
    if rmeta is None:
        candidate_rmeta = rlib.with_suffix('.rmeta')
        if candidate_rmeta.is_file():
            rmeta = candidate_rmeta
        else:
            for found in sorted((rlib.parent / 'build/ferrisma-libaom').glob('*/out/libaom.rmeta')):
                rmeta = found
                break
    if rmeta is not None:
        sibling_rlib = rmeta.with_suffix('.rlib')
        if sibling_rlib.is_file():
            rlib = sibling_rlib
        if rmeta.parent not in dep_dirs:
            dep_dirs.append(rmeta.parent)
    return rlib, rmeta, dep_dirs


def run_rust_dsp_golden(dump_path):
    """Run the native Rust `dsp_golden` test in release mode and return its cases map."""
    env = dict(os.environ, AOM_DUMP_DSP_GOLDEN=str(dump_path))
    subprocess.run(
        [
            'cargo',
            'test',
            '--locked',
            '--release',
            '-p',
            'ferrisma-libaom',
            '--test',
            'dsp_golden',
            '--',
            '--nocapture',
        ],
        cwd=REPO_ROOT,
        env=env,
        check=True,
    )
    return json.loads(dump_path.read_text())['cases']


def run_c_reference_dsp_golden(work_dir, oracle_archive, reference_symbols, rlib, rmeta, dep_dirs):
    """Compile and run the staged C-reference-bound `dsp_golden` harness."""
    stage = work_dir / 'src'
    if stage.exists():
        shutil.rmtree(stage)
    (stage / 'dsp_golden').mkdir(parents=True)
    (stage / 'simd').mkdir(parents=True)

    shutil.copy2(SIMD_DIR / 'acm_random.rs', stage / 'simd/acm_random.rs')

    all_bound = set()
    for rel in [Path('dsp_golden.rs')] + [
        Path('dsp_golden') / p.name for p in sorted(DSP_GOLDEN_DIR.glob('*.rs'))
    ]:
        src_text = (TESTS_DIR / rel).read_text()
        rewritten, bound = rewrite_extern_blocks_for_c_reference(src_text, reference_symbols)
        all_bound.update(bound)
        (stage / rel).write_text(rewritten)

    binary = work_dir / 'dsp_golden_c_ref'
    link_map = work_dir / 'dsp_golden_c_ref.map'
    map_flag = (
        f'-C link-arg=-Wl,-map,{link_map}'
        if sys.platform == 'darwin'
        else f'-C link-arg=-Wl,-Map,{link_map},--cref'
    )
    dep_flags = []
    for d in dep_dirs:
        dep_flags.extend(['-L', f'dependency={d}'])
    rustc_cmd = [
        'rustc',
        '--edition=2021',
        '--test',
        '-O',
        '-C',
        'panic=unwind',
        '--extern',
        f'aom={rlib}',
        *dep_flags,
        '-L',
        f'native={oracle_archive.parent}',
        '-l',
        f'static={oracle_archive.stem.removeprefix("lib")}',
        *map_flag.split(),
        str(stage / 'dsp_golden.rs'),
        '-o',
        str(binary),
    ]
    if rmeta is not None and rmeta.is_file():
        idx = rustc_cmd.index('--extern') + 2
        rustc_cmd[idx:idx] = ['--extern', f'aom={rmeta}']
    rustc_env = dict(
        os.environ,
        CARGO_MANIFEST_DIR=str(ROOT / 'crates/aom'),
        CARGO_PKG_VERSION='0.2.0',
    )
    subprocess.run(rustc_cmd, cwd=REPO_ROOT, env=rustc_env, check=True)

    # Audit linker map to prove every bound scalar DSP symbol resolved inside libaom-reference.a.
    owners, _ = consumer_owners(link_map)
    verified_c_symbols = set()
    for sym in sorted(all_bound):
        prefixed = aom_reference.PREFIX + sym
        owner = owners.get(prefixed)
        if owner is None:
            raise SystemExit(
                f'C-reference linker audit failed: {prefixed} was not linked in {link_map}'
            )
        if not owner.startswith(str(oracle_archive) + '('):
            raise SystemExit(
                f'C-reference linker audit failed: {prefixed} supplied outside isolated C archive: {owner}'
            )
        verified_c_symbols.add(sym)

    c_dump = work_dir / 'c_dsp.json'
    c_dump.unlink(missing_ok=True)
    env = dict(os.environ, AOM_DUMP_DSP_GOLDEN=str(c_dump))
    subprocess.run([str(binary), '--nocapture'], cwd=REPO_ROOT, env=env, check=True)
    c_cases = json.loads(c_dump.read_text())['cases']
    return c_cases, len(verified_c_symbols), hashlib.sha256(link_map.read_bytes()).hexdigest()


def load_applied_patches():
    patches_dir = ROOT / 'crates/aom/patches'
    if not patches_dir.is_dir():
        return []
    result = []
    for p in sorted(patches_dir.glob('*.patch')):
        result.append(dict(file=p.name, sha256=hashlib.sha256(p.read_bytes()).hexdigest()))
    return result


def build_golden_document(cases, ref_profile, oracle_record, oracle_suites, oracle_subjects, linked_symbols):
    source_meta = json.loads((ROOT / 'provenance/aom-source.json').read_text())
    role_counts = {}
    for name in sorted(cases):
        family = name.split('/', 1)[0]
        role_counts[family] = role_counts.get(family, 0) + 1

    return {
        'schema_version': SCHEMA_VERSION,
        'crate_version': '0.2.0',
        'check': CHECK_DESCRIPTION,
        'seed_generator': SEED_GENERATOR_DESCRIPTION,
        'floating_point': FLOATING_POINT_DESCRIPTION,
        'provenance': {
            'upstream_aom_revision': source_meta['revision'],
            'oracle_suites': oracle_suites,
            'oracle_subjects': oracle_subjects,
            'total_cases': len(cases),
            'c_confirmed': True,
            'c_confirmed_cases': len(cases),
            'c_reference_profile': host_profile_name(),
            'c_reference_config_sha256': ref_profile['config_sha256'],
            'c_reference_archive_sha256': ref_profile['archive_sha256'],
            'c_reference_isolated_archive_sha256': oracle_record['archive_sha256'],
            'c_reference_compiler': ref_profile['compiler'],
            'c_reference_flags': ref_profile['c_flags'],
            'c_reference_linked_symbols': linked_symbols,
            'applied_patches': load_applied_patches(),
            'verification_tool': 'tools/generate_aom_dsp_golden.py',
            'role_counts': dict(sorted(role_counts.items())),
        },
        'cases': dict(sorted(cases.items())),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        '--write',
        action='store_true',
        help='Write C-confirmed golden/dsp.json after proving 100%% C-vs-Rust equality',
    )
    parser.add_argument(
        '--check',
        action='store_true',
        help='Verify golden/dsp.json matches both the C reference and Rust port (default)',
    )
    parser.add_argument(
        '--build-reference',
        action='store_true',
        help='Build build/aom-native-release/libaom.a via tools/build_aom.py --library-only if missing',
    )
    parser.add_argument(
        '--reference-build',
        type=Path,
        default=ROOT / 'build/aom-native-release',
        help='Path to the portable non-contracting C reference build directory',
    )
    parser.add_argument('--jobs', type=int, default=8)
    args = parser.parse_args()

    ensure_llvm_prefix()
    oracle_suites, oracle_subjects = audit_oracle_coverage()

    ref_build = args.reference_build.resolve()
    if not (ref_build / 'libaom.a').is_file():
        if not args.build_reference:
            raise SystemExit(
                f'Missing portable C reference at {ref_build / "libaom.a"}. '
                'Run `python3 codecs/libavif-rs/tools/build_aom.py --library-only` or pass --build-reference.'
            )
        subprocess.run(
            [
                sys.executable,
                str(ROOT / 'tools/build_aom.py'),
                '--library-only',
                '--jobs',
                str(args.jobs),
            ],
            cwd=ROOT,
            check=True,
        )

    ref_profile = json.loads((ref_build / 'reference-profile.json').read_text())
    if ref_profile.get('profile') != 'release' or ref_profile.get('simd') != 'generic':
        raise SystemExit(
            f'Expected portable generic release C reference, got profile={ref_profile.get("profile")} '
            f'simd={ref_profile.get("simd")}'
        )
    if ref_profile.get('fp_contract') != 'off':
        raise SystemExit('C reference must be built with -ffp-contract=off (ADR 0024)')

    oracle_archive, reference_symbols, oracle_record = aom_reference.reference_archive(
        'release', ref_build
    )
    rlib, rmeta, dep_dirs = build_rust_aom_rlib()

    work_dir = ROOT / 'build/aom-dsp-golden-c'
    work_dir.mkdir(parents=True, exist_ok=True)

    rust_cases = run_rust_dsp_golden(work_dir / 'rust_dsp.json')
    c_cases, linked_symbols, _map_sha = run_c_reference_dsp_golden(
        work_dir, oracle_archive, reference_symbols, rlib, rmeta, dep_dirs
    )

    if set(rust_cases) != set(c_cases):
        only_rust = sorted(set(rust_cases) - set(c_cases))
        only_c = sorted(set(c_cases) - set(rust_cases))
        raise SystemExit(f'Case inventory mismatch: only_rust={only_rust}, only_c={only_c}')

    mismatches = []
    for name in sorted(c_cases):
        if c_cases[name] != rust_cases[name]:
            mismatches.append(f'  {name}: C={c_cases[name]} != Rust={rust_cases[name]}')
    if mismatches:
        raise SystemExit(
            f'{len(mismatches)} C-reference vs Rust DSP golden mismatch(es):\n'
            + '\n'.join(mismatches)
        )

    doc = build_golden_document(
        c_cases, ref_profile, oracle_record, oracle_suites, oracle_subjects, linked_symbols
    )

    if args.write:
        GOLDEN_PATH.write_text(json.dumps(doc, indent=2) + '\n')
        print(
            f'Wrote {GOLDEN_PATH}: {len(c_cases)} of {len(c_cases)} DSP golden cases '
            f'C-confirmed against {ref_build / "libaom.a"} ({linked_symbols} isolated C symbols audited, '
            f'{oracle_suites} oracle suites / {oracle_subjects} subjects covered).'
        )
        return

    if not GOLDEN_PATH.is_file():
        raise SystemExit(f'Missing {GOLDEN_PATH}')
    committed = json.loads(GOLDEN_PATH.read_text())
    committed_cases = committed.get('cases', {})
    if committed_cases != c_cases:
        diffs = []
        for k in sorted(set(committed_cases) | set(c_cases)):
            if committed_cases.get(k) != c_cases.get(k):
                diffs.append(
                    f'  {k}: committed={committed_cases.get(k)} observed_c={c_cases.get(k)}'
                )
        raise SystemExit(
            f'{len(diffs)} DSP golden mismatch(es) against {GOLDEN_PATH}:\n' + '\n'.join(diffs)
        )
    prov = committed.get('provenance', {})
    for key in ('upstream_aom_revision', 'oracle_suites', 'oracle_subjects', 'total_cases',
                'c_confirmed', 'c_confirmed_cases', 'role_counts'):
        if prov.get(key) != doc['provenance'][key]:
            raise SystemExit(
                f'Provenance mismatch for {key}: committed={prov.get(key)!r} '
                f'observed={doc["provenance"][key]!r}'
            )
    print(
        f'OK: {len(c_cases)} of {len(c_cases)} DSP golden cases in {GOLDEN_PATH.name} match both '
        f'the isolated C reference ({linked_symbols} symbols audited) and Rust ferrisma-libaom '
        f'({oracle_suites} oracle suites / {oracle_subjects} subjects).'
    )


if __name__ == '__main__':
    main()
