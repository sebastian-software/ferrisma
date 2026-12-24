#!/usr/bin/env python3
"""Compare the owned libaom kernel selection with the generated C headers.

Usage: python3 tools/check_aom_dispatch.py [--write-headers]

The Rust sources are maintained directly (ADR 0059). For each target this check
requires that

1. the committed dispatch headers (`crates/aom/reference/one-source/<platform>/dispatch`)
   are what the original `cmake/rtcd.pl` generates for the kernels listed in
   `crates/aom/rtcd/*.pl`;
2. each `setup_rtcd_internal` holds exactly the assignments of its header, in
   order and with the same CPU guard, and nothing else;
3. no other unit uses the scalar `<function>_c` of a dispatched function,
   except where the original C unit uses that scalar function itself.

`--write-headers` first regenerates the headers and their digests, after a
change of the lists in `crates/aom/rtcd/*.pl`.
"""
import argparse
import hashlib
import json
import re
import subprocess
from pathlib import Path

from aom_platform_projection import project

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / 'crates/aom/TRANSLATION.json'
REFERENCE = ROOT / 'crates/aom/reference/one-source'
TARGETS = {'macos': 'aarch64', 'linux': 'x86_64'}
# header -> (owned Rust unit, original definitions)
RTCD_UNITS = {'aom_dsp_rtcd': ('aom_dsp/aom_dsp_rtcd.rs', 'aom_dsp/aom_dsp_rtcd_defs.pl'),
              'av1_rtcd': ('av1/common/av1_rtcd.rs', 'av1/common/av1_rtcd_defs.pl'),
              'aom_scale_rtcd': ('aom_scale/aom_scale_rtcd.rs', 'aom_scale/aom_scale_rtcd.pl')}

HEADER_SETUP = re.compile(r'static void setup_rtcd_internal\(void\)\n\{\n(.*?)\n\}\n', re.S)
HEADER_CAPS = re.compile(r'int flags = (\w+)\(\);')
HEADER_ASSIGN = re.compile(r'(?:if \(flags & (HAS_\w+)\) )?(\w+) = (\w+);')

RUST_SETUP = re.compile(r'\nunsafe extern "C-unwind" fn setup_rtcd_internal\(\) \{\n(.*?)\n\}\n', re.S)
RUST_CAPS = re.compile(r'let mut flags: core::ffi::c_int = (\w+)\(\);')
# `name = Some(kernel as <type>) as Option<<type>>;`; the compiler checks the types.
ASSIGN = r'(\w+) = Some\(\s*(\w+)\s+as unsafe extern "C-unwind" fn\([^;{}]*;'
RUST_STATEMENT = re.compile(rf'\s*(?:if flags & (HAS_\w+) != 0 \{{\s*{ASSIGN}\s*\}}|{ASSIGN})')

LITERAL_OR_COMMENT = re.compile(r'''"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\\n])'|//[^\n]*|/\*.*?\*/''', re.S)
SCALAR_USE = re.compile(r'(?<!fn )\b(\w+)_c\b')
C_SCALAR_NAME = re.compile(r'\b\w+(?:\s*##\s*\w+)*\s*##\s*_c\b|\b\w+_c\b')


def generated_header(name, dispatch, reference):
    """The dispatch header the original generator writes for the listed kernels."""
    return subprocess.run(
        ['perl', ROOT / dispatch['generator'], f'--arch={dispatch["arch"]}', f'--sym={name}', *dispatch['options'],
         f'--config={reference / "config/aom_config.h"}', ROOT / 'upstream/aom' / RTCD_UNITS[name][1],
         ROOT / dispatch['overlay']], check=True, capture_output=True).stdout


def header_setup(header):
    """(capability function, [(guard or None, function, kernel)]) of a generated header."""
    lines = [line.strip() for line in HEADER_SETUP.search(header)[1].splitlines()]
    caps, assignments = None, []
    for line in lines:
        if line in ('', '(void)flags;'):
            continue
        if match := HEADER_CAPS.fullmatch(line):
            caps = match[1]
        elif match := HEADER_ASSIGN.fullmatch(line):
            assignments.append(match.groups())
        else:
            raise SystemExit(f'Unexpected statement in a generated setup_rtcd_internal: {line}')
    return caps, assignments


def rust_setup(source, label):
    """The same description of the one `setup_rtcd_internal` in a projected Rust unit."""
    bodies = RUST_SETUP.findall(source)
    if len(bodies) != 1:
        raise SystemExit(f'{label}: expected one setup_rtcd_internal, found {len(bodies)}')
    body = bodies[0].strip()
    caps = RUST_CAPS.match(body)
    if not caps:
        raise SystemExit(f'{label}: setup_rtcd_internal does not start with the CPU flags')
    position, assignments = caps.end(), []
    while position < len(body):
        match = RUST_STATEMENT.match(body, position)
        if not match:
            raise SystemExit(f'{label}: unexpected statement in setup_rtcd_internal: '
                             + ' '.join(body[position:position + 120].split()))
        guard, guarded, guarded_kernel, name, kernel = match.groups()
        assignments.append((guard, guarded or name, guarded_kernel or kernel))
        position = match.end()
    return caps[1], assignments


def setup_problems(source, header, label):
    """How a projected RTCD unit differs from its generated header."""
    expected_caps, expected = header_setup(header)
    caps, actual = rust_setup(source, label)
    problems = []
    if caps != expected_caps:
        problems.append(f'{label}: CPU flags come from {caps}, the header uses {expected_caps}')
    if actual != expected:
        only_rust = [entry for entry in actual if entry not in expected]
        only_header = [entry for entry in expected if entry not in actual]
        problems.append(f'{label}: kernel selection differs from the header; '
                        f'only in Rust: {only_rust[:5]}, only in the header: {only_header[:5]}'
                        + ('' if only_rust or only_header else ' (same assignments in another order)'))
    return problems


def scalar_names(c_source):
    """A pattern for the `_c` functions a C unit uses, also through token pasting.

    An uppercase segment next to `##` is a macro parameter. A name that starts
    its line, or follows only a return type there, is a definition or prototype.
    """
    c_source = LITERAL_OR_COMMENT.sub('""', c_source)
    patterns = set()
    for match in C_SCALAR_NAME.finditer(c_source):
        before = c_source[c_source.rfind('\n', 0, match.start()) + 1:match.start()]
        if re.fullmatch(r'(?:\s*(?!return\b)[A-Za-z_]\w*[\s*]+)?(?:[A-Za-z_]\w*[\s*]+)*', before) \
                and re.match(r'\s*\(', c_source[match.end():]):
            continue
        parts = [part.strip() for part in match[0].split('##')]
        patterns.add(''.join(r'\w+' if len(parts) > 1 and re.fullmatch('[A-Z][A-Z0-9_]*', part) else re.escape(part)
                             for part in parts))
    return re.compile('|'.join(sorted(patterns)) or '(?!)')


def bypassed(source, c_source, dispatched):
    """Dispatched functions whose scalar version a projected unit uses without the original doing so."""
    names = {match[1] for match in SCALAR_USE.finditer(LITERAL_OR_COMMENT.sub('""', source))} & dispatched
    original = scalar_names(c_source) if names else None
    return sorted(name for name in names if not original.fullmatch(name + '_c'))


def check():
    record = json.loads(MANIFEST.read_text())
    units = record['units']
    tree = 'crates/aom/src/libaom'
    problems, counts = [], {}
    for platform, arch in TARGETS.items():
        reference = REFERENCE / platform
        dispatch = record['targets'][platform]['rtcd_dispatch']
        dispatched, assignments = set(), 0
        for name, (unit, _) in RTCD_UNITS.items():
            content = (reference / f'dispatch/config/{name}.h').read_bytes()
            if content != generated_header(name, dispatch, reference):
                problems.append(f'{platform} {name}.h: differs from the output of {dispatch["generator"]}')
            if hashlib.sha256(content).hexdigest() != dispatch['headers'][f'config/{name}.h']:
                problems.append(f'{platform} {name}.h: differs from the digest in TRANSLATION.json')
            header = content.decode()
            source = project((ROOT / tree / unit).read_text(), arch)
            problems += setup_problems(source, header, f'{unit} ({arch})')
            entries = header_setup(header)[1]
            dispatched |= {function for _, function, _ in entries}
            assignments += len(entries)
        for unit in units:
            rust = unit['rust']
            if rust.removeprefix(tree + '/') in [unit for unit, _ in RTCD_UNITS.values()]:
                continue
            text = (ROOT / rust).read_text()
            if not dispatched & {match[1] for match in SCALAR_USE.finditer(text)}:
                continue
            for function in bypassed(project(text, arch), (ROOT / unit['source']).read_text(), dispatched):
                problems.append(f'{rust} ({arch}): uses {function}_c directly instead of the dispatched {function}')
        counts[arch] = (len(dispatched), assignments)
    if problems:
        raise SystemExit('\n'.join(problems))
    return counts


def write_headers():
    record = json.loads(MANIFEST.read_text())
    for platform in TARGETS:
        target = record['targets'][platform]
        for name in RTCD_UNITS:
            content = generated_header(name, target['rtcd_dispatch'], REFERENCE / platform)
            (REFERENCE / platform / f'dispatch/config/{name}.h').write_bytes(content)
            digest = hashlib.sha256(content).hexdigest()
            target['rtcd_dispatch']['headers'][f'config/{name}.h'] = digest
            target['presentation_headers'][f'dispatch/config/{name}.h'] = digest
    MANIFEST.write_text(json.dumps(record, indent=2) + '\n')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--write-headers', action='store_true', help='regenerate the committed dispatch headers first')
    if parser.parse_args().write_headers:
        write_headers()
    for arch, (functions, assignments) in check().items():
        print(f'{arch}: {functions} dispatched functions, {assignments} assignments match the generated headers')


if __name__ == '__main__':
    main()
