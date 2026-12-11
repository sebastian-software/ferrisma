#!/usr/bin/env python3
"""Verify AVIF port crate artifact types, zero unprefixed C exports, and C coexistence.

Usage:
    python3 -I tools/check_symbol_isolation.py [--target-dir DIR]

Checks (issue #497):
1. Default `cargo build` of all four published AVIF crates (`ferrisma-libavif`,
   `ferrisma-libaom`, `ferrisma-dav1d`, `ferrisma-libavif-sharpyuv`) emits ONLY
   `.rlib` artifacts and NO `.a`, `.dylib`, or `.so` files.
2. Every compiled codegen unit inside each default `.rlib` exports ZERO
   non-Rust-mangled global symbols outside `ferrisma_*` (and standard compiler
   runtime symbols).
3. A real C object compiled with `cc` defining `avifDecoderCreate`,
   `dav1d_open`, `aom_codec_version`, and `SharpYuvInit` links cleanly into a
   C/Rust executable alongside default `ferrisma-libavif` with zero duplicate
   symbol errors and zero symbol interposition.
4. Building `ferrisma-libavif` with `--features c-abi --crate-type staticlib`
   still exports the exact unprefixed C ABI symbols (`avifDecoderCreate`,
   `dav1d_open`, `aom_codec_version`, `SharpYuvInit`, etc.).
"""
from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PACKAGES = (
    ('ferrisma-libavif', 'libavif'),
    ('ferrisma-libaom', 'libaom'),
    ('ferrisma-dav1d', 'libdav1d'),
    ('ferrisma-libavif-sharpyuv', 'libsharpyuv'),
)
REQUIRED_C_ABI_SYMBOLS = (
    'avifDecoderCreate',
    'avifVersion',
    'dav1d_open',
    'dav1d_version',
    'aom_codec_version',
    'SharpYuvInit',
    'SharpYuvGetVersion',
)
# Rust-mangled symbols (v0 `_R...` and legacy `_ZN...`), compiler-internal helpers,
# and DWARF/Mach-O/ELF metadata symbols are not C ABI exports.
ALLOWED_NON_FERRISMA_RE = re.compile(
    r'^(?:'
    r'_?R[A-Za-z0-9_$]+|'          # Rust v0 mangling
    r'_?ZN[A-Za-z0-9_.$]+|'        # Rust legacy mangling
    r'__rustc[A-Za-z0-9_.$]*|'     # rustc shim symbols
    r'rust_eh_personality|'        # unwind personality
    r'DW\.ref\.[A-Za-z0-9_.$]+|'   # ELF DWARF reference
    r'\.L[A-Za-z0-9_.$]+|'         # local ELF labels
    r'l_?anon\.[A-Za-z0-9_.$]+|'   # Mach-O anonymous constants
    r'GCC_except_table[0-9]+'      # EH tables
    r')$'
)


def defined_symbols_in_archive(
    archive: Path,
    work_dir: Path,
    stem: str,
    prefixes: tuple[str, ...] | None = None,
) -> set[str]:
    """Return all globally defined symbol names in codec `.rcgu.o` members of `archive`."""
    members = subprocess.check_output(['ar', '-t', str(archive)], text=True).splitlines()
    rcgu = [
        m
        for m in members
        if m.endswith('.rcgu.o') and (prefixes is None or m.startswith(prefixes))
    ]
    if not rcgu:
        raise SystemExit(f'No .rcgu.o members found in {archive}')
    obj_dir = work_dir / f'objs-{stem}'
    obj_dir.mkdir(parents=True, exist_ok=True)
    defined: set[str] = set()
    for member in rcgu:
        out = obj_dir / Path(member).name
        out.write_bytes(subprocess.check_output(['ar', '-p', str(archive), member]))
        nm_out = subprocess.check_output(['nm', '-g', str(out)], text=True)
        for line in nm_out.splitlines():
            parts = line.split()
            if len(parts) != 3 or parts[1].upper() == 'U':
                continue
            name = parts[2]
            if sys.platform == 'darwin' and name.startswith('_'):
                name = name[1:]
            defined.add(name)
    return defined


def is_isolated_symbol(name: str) -> bool:
    return name.startswith('ferrisma_') or bool(ALLOWED_NON_FERRISMA_RE.match(name))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--target-dir', type=Path, default=None)
    args = parser.parse_args(argv)

    with tempfile.TemporaryDirectory(prefix='avif-symbol-isolation-') as tmp:
        work = Path(tmp)
        target_dir = args.target_dir or (work / 'target')

        # 1. Build all four AVIF crates with default features (no `c-abi`).
        cmd = [
            'cargo',
            'build',
            '--locked',
            '--offline',
            '--target-dir',
            str(target_dir),
        ]
        for pkg, _ in PACKAGES:
            cmd += ['-p', pkg]
        subprocess.run(cmd, cwd=ROOT, check=True)

        debug_dir = target_dir / 'debug'
        # Verify NO staticlib (.a) or cdylib (.dylib/.so) artifacts were emitted.
        for _, lib_stem in PACKAGES:
            for ext in ('.a', '.dylib', '.so'):
                forbidden = debug_dir / f'{lib_stem}{ext}'
                if forbidden.exists():
                    raise SystemExit(f'Forbidden default build artifact emitted: {forbidden}')
            rlib = debug_dir / f'{lib_stem}.rlib'
            if not rlib.is_file():
                raise SystemExit(f'Expected default rlib missing: {rlib}')

        # 2. Audit every defined global symbol across all four default `.rlib`s.
        leaked: dict[str, list[str]] = {}
        total_ferrisma = 0
        for pkg, lib_stem in PACKAGES:
            rlib = debug_dir / f'{lib_stem}.rlib'
            syms = defined_symbols_in_archive(rlib, work, lib_stem)
            bad = sorted(s for s in syms if not is_isolated_symbol(s))
            if bad:
                leaked[pkg] = bad
            total_ferrisma += sum(1 for s in syms if s.startswith('ferrisma_'))
        if leaked:
            lines = ['Leaked unprefixed global symbols in default AVIF builds:']
            for pkg, names in leaked.items():
                lines.append(f'  {pkg}: {len(names)} symbol(s), e.g. {names[:10]}')
            raise SystemExit('\n'.join(lines))
        print(
            f'Default build OK: 0 .a/.dylib/.so artifacts, 0 leaked C symbols '
            f'({total_ferrisma} ferrisma_* symbols across 4 rlibs)'
        )

        # 3. Real C object collision test using `cc` + default `ferrisma-libavif`.
        c_src = work / 'colliding_c_codecs.c'
        c_obj = work / 'colliding_c_codecs.o'
        c_lib = work / 'libcolliding_c_codecs.a'
        c_src.write_text(
            '#include <stddef.h>\n'
            'void *avifDecoderCreate(void) { return NULL; }\n'
            'int dav1d_open(void **ctx, const void *settings) { (void)ctx; (void)settings; return -777; }\n'
            'int aom_codec_version(void) { return -999; }\n'
            'void SharpYuvInit(void *cpu) { (void)cpu; }\n'
            'int colliding_c_check(void) {\n'
            '    SharpYuvInit(NULL);\n'
            '    return (avifDecoderCreate() == NULL && dav1d_open(NULL, NULL) == -777 && aom_codec_version() == -999) ? 42 : 1;\n'
            '}\n',
            encoding='utf-8',
        )
        cc = os.environ.get('CC', 'cc')
        subprocess.run([cc, '-std=c11', '-O2', '-c', str(c_src), '-o', str(c_obj)], check=True)
        subprocess.run(['ar', 'rcs', str(c_lib), str(c_obj)], check=True)

        # Build a default staticlib of ferrisma-libavif (still WITHOUT c-abi) and link
        # it together with our colliding C static library and a C main driver!
        default_static_dir = work / 'target-default-static'
        subprocess.run(
            [
                'cargo',
                'rustc',
                '-p',
                'ferrisma-libavif',
                '--locked',
                '--offline',
                '--lib',
                '--crate-type',
                'staticlib',
                '--target-dir',
                str(default_static_dir),
            ],
            cwd=ROOT,
            check=True,
        )
        default_archive = default_static_dir / 'debug/libavif.a'
        driver_c = work / 'driver.c'
        driver_bin = work / 'driver'
        driver_c.write_text(
            '#include <stdio.h>\n'
            '#include <string.h>\n'
            'extern int colliding_c_check(void);\n'
            'extern const char *ferrisma_avifVersion(void);\n'
            'extern int ferrisma_aom_codec_version(void);\n'
            'extern const char *ferrisma_dav1d_version(void);\n'
            'extern int ferrisma_SharpYuvGetVersion(void);\n'
            'int main(void) {\n'
            '    if (colliding_c_check() != 42) return 10;\n'
            '    const char *av = ferrisma_avifVersion();\n'
            '    const char *dv = ferrisma_dav1d_version();\n'
            '    int aomv = ferrisma_aom_codec_version();\n'
            '    int syv = ferrisma_SharpYuvGetVersion();\n'
            '    if (!av || av[0] != \'1\' || !dv || dv[0] != \'1\' || aomv <= 0 || syv <= 0) return 11;\n'
            '    printf("C collision link OK: avif=%s dav1d=%s aom=%d sharpyuv=%d\\n", av, dv, aomv, syv);\n'
            '    return 0;\n'
            '}\n',
            encoding='utf-8',
        )
        sys_libs = ['-lpthread', '-lm']
        if sys.platform == 'darwin':
            sys_libs += ['-liconv', '-lresolv']
        else:
            sys_libs += ['-ldl']
        subprocess.run(
            [cc, '-std=c11', str(driver_c), str(c_lib), str(default_archive), *sys_libs, '-o', str(driver_bin)],
            check=True,
        )
        out = subprocess.check_output([str(driver_bin)], text=True).strip()
        print(out)

        # 4. Build with `--features c-abi --crate-type staticlib` and confirm unprefixed exports.
        c_abi_dir = work / 'target-c-abi'
        subprocess.run(
            [
                'cargo',
                'rustc',
                '-p',
                'ferrisma-libavif',
                '--locked',
                '--offline',
                '--lib',
                '--features',
                'c-abi',
                '--crate-type',
                'staticlib',
                '--target-dir',
                str(c_abi_dir),
            ],
            cwd=ROOT,
            check=True,
        )
        c_abi_archive = c_abi_dir / 'debug/libavif.a'
        # Inspect codec codegen objects directly (Apple's nm cannot parse newer
        # LLVM bitcode embedded in prebuilt Rust std runtime members).
        c_abi_syms = defined_symbols_in_archive(
            c_abi_archive,
            work,
            'c-abi',
            prefixes=('avif.', 'avif-', 'aom.', 'aom-', 'dav1d.', 'dav1d-', 'sharpyuv.', 'sharpyuv-'),
        )
        missing = [s for s in REQUIRED_C_ABI_SYMBOLS if s not in c_abi_syms]
        if missing:
            raise SystemExit(f'--features c-abi missing expected unprefixed symbols: {missing}')
        print(
            f'--features c-abi staticlib OK: verified {len(REQUIRED_C_ABI_SYMBOLS)} unprefixed '
            f'C ABI symbols ({len(c_abi_syms)} total defined symbols)'
        )

    return 0


if __name__ == '__main__':
    raise SystemExit(main())
