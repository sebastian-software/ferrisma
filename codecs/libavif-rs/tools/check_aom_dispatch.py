#!/usr/bin/env python3
"""Compare the owned libaom kernel selection with the generated C headers.

Usage: python3 tools/check_aom_dispatch.py

The Rust sources are maintained directly (ADR 0059). For each target this check
requires that

1. each `setup_rtcd_internal` holds exactly the assignments of the committed
   generated header (`crates/aom/reference/one-source/<platform>/dispatch`), in
   order and with the same CPU guard, and nothing else;
2. no other unit uses the scalar `<function>_c` of a dispatched function,
   except where the original C unit names that scalar function itself.
"""
import hashlib
import json
import re
from pathlib import Path

from aom_platform_projection import project

ROOT = Path(__file__).resolve().parents[1]
TARGETS = {'macos': 'aarch64', 'linux': 'x86_64'}
RTCD_UNITS = {'aom_dsp_rtcd.h': 'aom_dsp/aom_dsp_rtcd.rs',
              'av1_rtcd.h': 'av1/common/av1_rtcd.rs',
              'aom_scale_rtcd.h': 'aom_scale/aom_scale_rtcd.rs'}

HEADER_SETUP = re.compile(r'static void setup_rtcd_internal\(void\)\n\{\n(.*?)\n\}\n', re.S)
HEADER_CAPS = re.compile(r'int flags = (\w+)\(\);')
HEADER_ASSIGN = re.compile(r'(?:if \(flags & (HAS_\w+)\) )?(\w+) = (\w+);')

RUST_SETUP = re.compile(r'\nunsafe extern "C-unwind" fn setup_rtcd_internal\(\) \{\n(.*?)\n\}\n', re.S)
RUST_CAPS = re.compile(r'let mut flags: core::ffi::c_int = (\w+)\(\);')
# `name = Some(kernel as <type>) as Option<<type>>;`; the compiler checks the types.
ASSIGN = r'(\w+) = Some\(\s*(\w+)\s+as unsafe extern "C-unwind" fn\([^;{}]*;'
RUST_STATEMENT = re.compile(rf'\s*(?:if flags & (HAS_\w+) != 0 \{{\s*{ASSIGN}\s*\}}|{ASSIGN})')

LITERAL_OR_COMMENT = re.compile(r'"(?:\\.|[^"\\])*"|//[^\n]*', re.S)
SCALAR_USE = re.compile(r'(?<!fn )\b(\w+)_c\b')
C_SCALAR_NAME = re.compile(r'\b\w+(?:\s*##\s*\w+)*\s*##\s*_c\b|\b\w+_c\b')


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
    """A pattern for the `_c` functions a C unit names, also through token pasting.

    An uppercase segment next to `##` is a macro parameter.
    """
    patterns = set()
    for match in C_SCALAR_NAME.finditer(c_source):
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
    record = json.loads((ROOT / 'crates/aom/TRANSLATION.json').read_text())
    units = record['units']
    tree = 'crates/aom/src/libaom'
    problems, counts = [], {}
    for platform, arch in TARGETS.items():
        headers = ROOT / 'crates/aom/reference/one-source' / platform / 'dispatch/config'
        dispatched, assignments = set(), 0
        for name, unit in RTCD_UNITS.items():
            header = (headers / name).read_text()
            recorded = record['targets'][platform]['rtcd_dispatch']['headers'][f'config/{name}']
            if hashlib.sha256(header.encode()).hexdigest() != recorded:
                problems.append(f'{platform} {name}: differs from the digest in TRANSLATION.json')
            source = project((ROOT / tree / unit).read_text(), arch)
            problems += setup_problems(source, header, f'{unit} ({arch})')
            entries = header_setup(header)[1]
            dispatched |= {function for _, function, _ in entries}
            assignments += len(entries)
        for unit in units:
            rust = unit['rust']
            if rust.removeprefix(tree + '/') in RTCD_UNITS.values():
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


def main():
    for arch, (functions, assignments) in check().items():
        print(f'{arch}: {functions} dispatched functions, {assignments} assignments match the generated headers')


if __name__ == '__main__':
    main()
