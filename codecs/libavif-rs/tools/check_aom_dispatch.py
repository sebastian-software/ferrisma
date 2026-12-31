#!/usr/bin/env python3
"""Compare the owned libaom kernel selection with the generated C headers.

Usage: python3 tools/check_aom_dispatch.py [--write-headers]

The Rust sources are maintained directly (ADR 0059). For each target this check
requires that

1. the committed dispatch headers (`crates/aom/reference/one-source/<platform>/dispatch`)
   are what the original `cmake/rtcd.pl` generates for the kernels listed in
   `crates/aom/rtcd/*.pl`;
2. each `setup_rtcd_internal` holds exactly the assignments of its header, in
   order and with the same CPU guard, and nothing else; the unit imports each
   kernel once, by its own name, exports exactly the dispatched functions as
   `OnceLock`-backed `LazyLock` dispatch slots with the type of the scalar
   definition, and contains no `static mut`; exactly one function of the crate
   has the name of a kernel; every `HAS_*` flag has the value of the original
   header;
3. no other unit and no shared module uses the scalar `<function>_c` of a
   dispatched function, except where the original C unit uses that scalar
   function itself. The SIMD kernels may call it, but not pass it on by another name.

`--write-headers` first regenerates the headers and the recorded digests, after a
change of the lists in `crates/aom/rtcd/*.pl`.
"""
import argparse
from bisect import bisect_right
import hashlib
import json
import re
import subprocess
from collections import Counter
from functools import lru_cache
from pathlib import Path

import aom_platform_projection
from source_text import blank

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / 'crates/aom/TRANSLATION.json'
REFERENCE = ROOT / 'crates/aom/reference/one-source'
TARGETS = {'macos': 'aarch64', 'linux': 'x86_64'}
GENERATOR = 'upstream/aom/cmake/rtcd.pl'
# The owner's instruction-set choice: every extension without ported kernels is disabled.
FLAG_HEADERS = {'macos': 'upstream/aom/aom_ports/arm.h', 'linux': 'upstream/aom/aom_ports/x86.h'}
DISPATCH = {
    'macos': dict(generator=GENERATOR, arch='arm64', overlay='crates/aom/rtcd/arm64.pl',
                  options=['--require-c', '--disable-arm_crc32', '--disable-neon_dotprod', '--disable-neon_i8mm',
                           '--disable-sve', '--disable-sve2']),
    'linux': dict(generator=GENERATOR, arch='x86_64', overlay='crates/aom/rtcd/x86_64.pl',
                  options=['--require-c', '--disable-mmx', '--disable-sse', '--disable-sse4_2', '--disable-avx',
                           '--disable-avx512']),
}
# header -> (owned Rust unit, original definitions)
RTCD_UNITS = {'aom_dsp_rtcd': ('aom_dsp/aom_dsp_rtcd.rs', 'aom_dsp/aom_dsp_rtcd_defs.pl'),
              'av1_rtcd': ('av1/common/av1_rtcd.rs', 'av1/common/av1_rtcd_defs.pl'),
              'aom_scale_rtcd': ('aom_scale/aom_scale_rtcd.rs', 'aom_scale/aom_scale_rtcd.pl')}

HEADER_SETUP = re.compile(r'static void setup_rtcd_internal\(void\)\n\{\n(.*?)\n\}\n', re.S)
HEADER_CAPS = re.compile(r'int flags = (\w+)\(\);')
HEADER_ASSIGN = re.compile(r'(?:if \(flags & (HAS_\w+)\) )?(\w+) = (\w+);')

RUST_SETUP = re.compile(r'\nfn setup_rtcd_internal\(\)(?: -> (\w+))? \{\n(.*?)\n\}\n', re.S)
RUST_CAPS = re.compile(r'let flags: i32 = (\w+)\(\);')
RUST_TABLE_INIT = re.compile(r'\s*let mut rtcd = (\w+)::default\(\);')
RUST_STATEMENT = re.compile(r'\s*(?:if flags & (HAS_\w+) != 0 \{([^;{}]*;)\s*\}|([^;{}]*;))')
# Without white space. The compiler holds a kernel to the type of the pointer.
RUST_ASSIGN = re.compile(r'rtcd\.(\w+)=Some\((\w+)\);')

IMPORT = re.compile(r'(?m)^use (crate(?:::\w+)+)::(\{[^{}]*\}|\w+);$')
RENAMED_IMPORT = re.compile(r'\buse\b[^;]*\bas\b[^;]*;')
MUT_STATIC = re.compile(r'\bstatic\s+mut\b')
POINTER = re.compile(r'(?m)^pub static (\w+)\s*:')
LAZY_POINTER = re.compile(
    r'(?m)^pub static (\w+):\s*LazyLock<\s*Option<\s*(unsafe extern "C-unwind" fn\([^;={}]*)\s*>,?\s*>\s*=\s*'
    r'LazyLock::new\(\s*\|\|\s*(\w+)\(\)\.(\w+)\s*\);$'
)
TABLE_ACCESSOR = re.compile(
    r'\bfn\s+(\w+)\(\)\s*->\s*&\'static\s+(\w+)\s*\{\s*(\w+)\.get_or_init\(setup_rtcd_internal\)\s*\}'
)
ONCE_INIT = re.compile(r'\.get_or_init\(setup_rtcd_internal\)')
DEFINITION = re.compile(r'(?m)^pub (?:unsafe )?extern "C-unwind" fn (\w+)_c\(([^{;]*?)\)\s*(->[^{;]*?)?\s*\{')
C_FLAG = re.compile(r'(?m)^#define (HAS_\w+) (.+)$')
RUST_FLAG = re.compile(r'(?m)^pub const (HAS_\w+): (?:i32|c_int|core::ffi::c_int) = (0x[0-9a-f]+|\d+ << \d+);')
# The hand-written Arm CPU detection has the flags of all extensions it knows.
ARM_DETECTION = 'crates/aom/src/simd/aom_ports/aarch64_cpudetect.rs'
SHARED_TYPES = 'crates/aom/src/libaom/types.rs'
# The modules that define CPU flags; `check` compares their values with C.
FLAG_MODULES = {SHARED_TYPES, ARM_DETECTION}
FLAG = re.compile(r'\bHAS_\w+')
# The safe fast paths have their own constants for the bits of AOM_SIMD_CAPS.
NAMED_FLAG = re.compile(r'(?m)^const AOM_(HAS_\w+): u64 = (0x[0-9a-f]+|\d+ << \d+);')
FLAG_IMPORT = re.compile(r'(?m)^use crate::types::\*;')
PARAMETER_NAME = re.compile(r'(?:^|(?<=,))(?:mut)?\w+:(?!:)')

KERNEL = re.compile(r'\b\w+_(?:c|neon|mmx|sse|sse2|sse3|ssse3|sse4_1|sse4_2|avx|avx2)\b')
# What decides how a name is used: `use` items, macro calls and definitions, and the tokens around it.
USE_ITEM = re.compile(r'(?P<public>\bpub(?:\([^)]*\))?\s+)?\buse\b\s*(?P<root>\w+)?[^;]*;')
MACRO = re.compile(r'\b\w+!(?:\s*\w+)?\s*(?=[\[({])')
BRACKET = re.compile(r'[\[\](){}]')
FUNCTION = re.compile(r'(?P<public>\bpub\b[^;{}]*)?\bfn\s*$')
FUNCTION_END = re.compile(r'(?:\[[^\]]*\]|[^;{\[])*([;{])')
FLAG_VALUE = re.compile(r'(?:[&!={]|\|=|\w\s*&\s*\(|\bHAS_\w+\s*\|)\s*$')
MODULE_FILE = re.compile(r'\binclude\s*!\s*(?:[\[({]\s*r?#*"([^"]*)")?|#\s*\[[^\]]*\bpath\s*=\s*r?#*"([^"]*)"')

SCALAR_USE = re.compile(r'(?<!fn )\b(\w+)_c\b')
C_SCALAR_NAME = re.compile(r'\b\w+(?:\s*##\s*\w+)*\s*##\s*_c\b|\b\w+_c\b')


@lru_cache(maxsize=None)
def project(source, arch):
    """The unit as one target compiles it; most units have no target-dependent item."""
    return aom_platform_projection.project(source, arch) if 'target_arch' in source else source


def normalized(code):
    """Code without white space and trailing commas."""
    return re.sub(r',([)>]|$)', r'\1', re.sub(r'\s+', '', code))


def scalar_types(source):
    """{function: type of its scalar definition `<function>_c`} of a Rust unit."""
    types = {}
    for name, parameters, result in DEFINITION.findall(source):
        parameters = PARAMETER_NAME.sub('', normalized(parameters))
        types[name] = normalized(f'unsafe extern "C-unwind" fn({parameters}) {result or "-> ()"}')
    return types


def clean(source, literals=False):
    """A Rust source without comments, optionally without literals, and without the `r#` of raw identifiers."""
    return re.sub(r'\br#(?=[A-Za-z_])', '', blank(source, literals=literals))


@lru_cache(maxsize=None)
def code(source, arch=None):
    """What one target compiles of a module, cleaned."""
    source = clean(project(source, arch) if arch else source, literals=True)
    # Without the space that long comments leave, so that neighboring tokens are near.
    return re.sub(r'(?<=\S)[ \t]{2,}', ' ', re.sub(r'\s*\n(?=[ \t]*\S)', '\n', source))


@lru_cache(maxsize=None)
def spans(source):
    """The start and end of every `use` item and of every macro call or definition of a module."""
    macros, end = [], 0
    for match in MACRO.finditer(source):
        if match.end() < end:
            continue
        depth = 0
        for bracket in BRACKET.finditer(source, match.end()):
            depth += 1 if bracket[0] in '[({' else -1
            if depth == 0:
                end = bracket.end()
                break
        macros.append((match.start(), end))
    return [(match.start(), match.end(), match) for match in USE_ITEM.finditer(source)], macros


def enclosing(items, position):
    """The item that contains a position; a one-element tuple sorts before every item that starts there."""
    index = bisect_right(items, (position,)) - 1
    return items[index] if index >= 0 and items[index][1] > position else None


def cpu_flags(definitions):
    """{name: value} of `HAS_*` definitions such as `0x80` or `(1 << 2)`, in C and in Rust."""
    flags = {}
    for name, value in definitions:
        base, _, shift = re.sub(r'[()\s]', '', value).partition('<<')
        flags[name] = int(base, 0) << int(shift or '0', 0)
    return flags


def uses_flags_only(source):
    """Whether a module only reads CPU flags, each as a value in an expression.

    Everything else could give the name another meaning: a definition of any
    kind, a parameter, a named import, or an argument of a macro.
    """
    items, macros = spans(source)
    return not any(enclosing(items, match.start()) or enclosing(macros, match.start())
                   or not FLAG_VALUE.search(source, max(0, match.start() - 80), match.start())
                   for match in FLAG.finditer(source))


def defined_flags(source, used=()):
    """{flag: value} of a projected module, or `None` if it defines one in another form or twice, or lacks a used one."""
    source = code(source)
    definitions = RUST_FLAG.findall(source)
    flags = cpu_flags(definitions)
    if not uses_flags_only(RUST_FLAG.sub('', source)) or len(flags) != len(definitions):
        return None
    return flags if flags.keys() >= {*used, *FLAG.findall(source)} else None


def flags_are_shared(source):
    """Whether a projected unit takes the CPU flags it uses from `types.rs` and defines none itself."""
    source = code(source)
    return not FLAG.search(source) or bool(FLAG_IMPORT.search(source)) and uses_flags_only(source)


def named_flags_match(source, flags):
    """Whether a module defines each `AOM_HAS_*` flag it names once, with the value of `HAS_*` in C."""
    source = code(source)
    definitions = NAMED_FLAG.findall(source)
    values = cpu_flags(definitions)
    return (len(values) == len(definitions) and values.keys() == set(re.findall(r'\bAOM_(HAS_\w+)', source))
            and all(flags.get(name) == value for name, value in values.items()))


def generated_header(name, platform):
    """The dispatch header the original generator writes for the listed kernels."""
    dispatch = DISPATCH[platform]
    return subprocess.run(
        ['perl', ROOT / dispatch['generator'], f'--arch={dispatch["arch"]}', f'--sym={name}', *dispatch['options'],
         f'--config={REFERENCE / platform / "config/aom_config.h"}', ROOT / 'upstream/aom' / RTCD_UNITS[name][1],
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
            guard, function, kernel = match.groups()
            # The generator only assigns a function's own kernels, each under its own extension.
            if kernel != f'{function}_{guard.removeprefix("HAS_").lower() if guard else "c"}':
                raise SystemExit(f'{kernel} is not the {guard or "scalar"} kernel of {function}')
            assignments.append(match.groups())
        else:
            raise SystemExit(f'Unexpected statement in a generated setup_rtcd_internal: {line}')
    return caps, assignments


def dispatch_symbols(platform):
    """The C functions the generated headers of a target use: every kernel, and the CPU detection of Arm.

    The x86 detection is a `static` function of a header, which each unit has as its own.
    """
    symbols = set()
    for name in RTCD_UNITS:
        caps, entries = header_setup((REFERENCE / platform / f'dispatch/config/{name}.h').read_text())
        symbols |= {kernel for _, _, kernel in entries} | ({caps} - {'x86_simd_caps'})
    return symbols


def rust_setup(source, label):
    """The same description of the one `setup_rtcd_internal` in a projected Rust unit."""
    bodies = RUST_SETUP.findall(source)
    if len(bodies) != 1:
        raise SystemExit(f'{label}: expected one setup_rtcd_internal, found {len(bodies)}')
    table_type, body = bodies[0][0], bodies[0][1].strip()
    caps = RUST_CAPS.match(body)
    if not caps:
        raise SystemExit(f'{label}: setup_rtcd_internal does not start with the CPU flags')
    position, assignments = caps.end(), []
    if table_type:
        init = RUST_TABLE_INIT.match(body, position)
        if not init or init[1] != table_type:
            raise SystemExit(f'{label}: setup_rtcd_internal does not initialize `let mut rtcd = {table_type}::default();`')
        position = init.end()
        if not re.search(r'(?:^|\s)rtcd$', body[position:]):
            raise SystemExit(f'{label}: setup_rtcd_internal does not return `rtcd`')
        body = body[:body.rfind('rtcd')].rstrip()
    while position < len(body):
        match = RUST_STATEMENT.match(body, position)
        statement = normalized(match[2] or match[3]) if match else ''
        assignment = RUST_ASSIGN.fullmatch(statement)
        if not assignment:
            raise SystemExit(f'{label}: unexpected statement in setup_rtcd_internal: '
                             + ' '.join(body[position:position + 120].split()))
        assignments.append((match[1], assignment[1], assignment[2]))
        position = match.end()
    return caps[1], table_type, assignments


def setup_problems(source, header, label, types):
    """How a projected RTCD unit differs from its generated header."""
    expected_caps, expected = header_setup(header)
    raw_source = source
    source = clean(source)
    caps, table_type, actual = rust_setup(source, label)
    problems = []
    if MUT_STATIC.search(clean(raw_source, literals=True)):
        problems.append(f'{label}: RTCD unit must not contain `static mut`')
    if caps != expected_caps:
        problems.append(f'{label}: CPU flags come from {caps}, the header uses {expected_caps}')
    if actual != expected:
        only_rust = [entry for entry in actual if entry not in expected]
        only_header = [entry for entry in expected if entry not in actual]
        problems.append(f'{label}: kernel selection differs from the header; '
                        f'only in Rust: {only_rust[:5]}, only in the header: {only_header[:5]}'
                        + ('' if only_rust or only_header else ' (same assignments in another order)'))
    imported = Counter(name for _, names in IMPORT.findall(source) for name in re.findall(r'\w+', names))
    kernels = {kernel for _, _, kernel in expected}
    if missing := sorted(kernel for kernel in kernels if imported[kernel] != 1):
        problems.append(f'{label}: no single import of {missing[:5]}')
    if renamed := [' '.join(match[0].split()) for match in RENAMED_IMPORT.finditer(source)]:
        problems.append(f'{label}: imports under another name: {renamed[:5]}')
    functions = sorted({function for _, function, _ in expected})
    pointers = LAZY_POINTER.findall(source)
    if other := [name for name, kind, _, _ in pointers if normalized(kind) != types.get(name)]:
        problems.append(f'{label}: the scalar definition has another type: {other[:5]}')
    if wrong_field := [name for name, _, _, field in pointers if field != name]:
        problems.append(f'{label}: LazyLock dispatch slot reads wrong field: {wrong_field[:5]}')
    if sorted(name for name, *_ in pointers) != functions or sorted(POINTER.findall(source)) != functions:
        problems.append(f'{label}: the exported dispatch slots are not exactly the dispatched functions')
    if functions:
        accessors = TABLE_ACCESSOR.findall(source)
        table_fns = {table_fn for _, _, table_fn, _ in pointers}
        if len(accessors) != 1 or accessors[0][1] != table_type or table_fns != {accessors[0][0]}:
            problems.append(f'{label}: RTCD dispatch slots do not read from a single OnceLock-backed {table_type}')
    elif not ONCE_INIT.search(source):
        problems.append(f'{label}: RTCD unit does not initialize setup_rtcd_internal via OnceLock')
    return problems


@lru_cache(maxsize=None)
def kernel_names(source):
    """How a module mentions kernels: `(definitions, functions, aliases)`.

    A plain import, a call, `Some(kernel)` and a private declaration without a
    body only refer to a kernel that is defined elsewhere. Every other mention
    counts as a definition: a function, any other item, a renaming import, and an
    argument of a macro, which may write a function of that name. The functions
    are the definitions of these two kinds, other than by renaming. The aliases are
    the mentions, definitions included, by which another module could reach the
    kernel through this one.
    """
    definitions, functions, aliases = Counter(), set(), set()
    items, macros = spans(source)
    for match in KERNEL.finditer(source):
        name, start, end = match[0], match.start(), match.end()
        before, after = source[max(0, start - 80):start].rstrip(), source[end:end + 80].lstrip()
        item = enclosing(items, start)
        written = False
        if macro := enclosing(macros, start):
            defined = alias = True
            written = not re.search(r'\bas$', before) and not source.startswith('macro_rules!', macro[0])
        elif item:
            defined = bool(re.search(r'\bas$', before)) or item[2]['root'] not in ('crate', 'self', 'super')
            alias = defined or bool(item[2]['public']) or bool(re.match(r'as\b', after))
        elif function := FUNCTION.search(source, max(0, start - 80), start):
            written = FUNCTION_END.match(source, end)[1] == '{'
            defined = alias = written or bool(function['public'])
        else:
            defined = not (after[:1] == '(' or re.search(r'\bSome\($', before) and after[:1] == ')')
            alias = after[:1] != '('
        definitions[name] += defined
        if written:
            functions.add(name)
        if alias:
            aliases.add(name)
    return definitions, functions, aliases


def kernel_problems(sources, kernels):
    """Kernels whose name does not stand for exactly one function in all `{module: source}` of a target.

    An import of such a name then means that function, whatever path it takes.
    """
    definitions, functions = Counter(), set()
    for source in sources.values():
        defined, written, _ = kernel_names(source)
        definitions.update(defined)
        functions |= written
    return sorted(kernel for kernel in kernels if definitions[kernel] != 1 or kernel not in functions)


def scalar_aliases(source):
    """Functions whose scalar version a module gives another name, exports again, or stores."""
    return {name[:-2] for name in kernel_names(source)[2] if name.endswith('_c')}


@lru_cache(maxsize=None)
def scalar_uses(source):
    return frozenset(SCALAR_USE.findall(source))


def unseen_files(source, directory, modules):
    """Files a module includes, or names with `#[path]`, that the scan of the crate does not see."""
    unseen = []
    for match in MODULE_FILE.finditer(clean(source)):
        name = match[1] or match[2]
        # A directory is the place of the files of an inline module.
        target = (directory / name).resolve() if name else None
        if not (target in modules or target and any(target in module.parents for module in modules)):
            unseen.append(match[0])
    return unseen


def scalar_names(c_source):
    """A pattern for the `_c` functions a C unit uses, also through token pasting.

    An uppercase segment next to `##` is a macro parameter. A name that starts
    its line, or follows only a return type there, is a definition or prototype.
    """
    c_source = blank(c_source, literals=True, nested=False)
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
    names = {match[1] for match in SCALAR_USE.finditer(clean(source, literals=True))} & dispatched
    original = scalar_names(c_source) if names else None
    return sorted(name for name in names if not original.fullmatch(name + '_c'))


# Units deliberately retired from the owned Rust tree (issue #743 Tier 1).
RETIRED_UNITS = frozenset({
    'crates/aom/src/libaom/av1/common/debugmodes.rs',
    'crates/aom/src/libaom/av1/encoder/av1_ext_ratectrl.rs',
    'crates/aom/src/libaom/av1/encoder/external_partition.rs',
    'crates/aom/src/libaom/generated/gen_src/aom_av1_no_op.rs',
    'crates/aom/src/libaom/generated/gen_src/aom_dsp_no_op.rs',
})


def check():
    record = json.loads(MANIFEST.read_text())
    units = record['units']
    tree = 'crates/aom/src/libaom'
    problems, counts = [], {}
    stale = sorted(RETIRED_UNITS - {unit['rust'] for unit in units})
    problems += [f'{rust}: listed in RETIRED_UNITS but not in TRANSLATION.json' for rust in stale]
    texts = {}
    for unit in units:
        rust = unit['rust']
        path = ROOT / rust
        if rust in RETIRED_UNITS:
            if path.exists():
                problems.append(f'{rust}: listed in RETIRED_UNITS but still exists')
            continue
        if not path.exists():
            problems.append(f'{rust}: missing from tree (not in RETIRED_UNITS)')
            continue
        texts[rust] = path.read_text()
    if problems:
        raise SystemExit('\n'.join(problems))
    others = {path.relative_to(ROOT).as_posix(): path.read_text() for path in sorted((ROOT / 'crates/aom/src').rglob('*.rs'))
              if path.relative_to(ROOT).as_posix() not in texts}
    modules = {**texts, **others}
    files = {(ROOT / module).resolve() for module in modules}
    problems += [f'{module}: the check does not see {file}' for module, text in modules.items()
                 for file in unseen_files(text, (ROOT / module).parent, files)]
    for platform, arch in TARGETS.items():
        reference = REFERENCE / platform
        dispatched, kernels, assignments, digests, types = set(), set(), 0, {}, {}
        for text in texts.values():
            if DEFINITION.search(text):
                types.update(scalar_types(clean(project(text, arch))))
        flags = cpu_flags(C_FLAG.findall((ROOT / FLAG_HEADERS[platform]).read_text()))
        # Every flag that a unit uses, in a guard or in the CPU detection. Other modules may belong to one target.
        used = {flag for text in texts.values() if 'HAS_' in text for flag in FLAG.findall(code(text, arch))}
        for module, names in ((SHARED_TYPES, used), *(((ARM_DETECTION, ()),) if arch == 'aarch64' else ())):
            actual = defined_flags(project((ROOT / module).read_text(), arch), names)
            if actual is None or any(flags.get(name) != value for name, value in actual.items()):
                problems.append(f'{module} ({arch}): the CPU flags differ from {FLAG_HEADERS[platform]}')
        for name, (unit, _) in RTCD_UNITS.items():
            content = (reference / f'dispatch/config/{name}.h').read_bytes()
            if content != generated_header(name, platform):
                problems.append(f'{platform} {name}.h: differs from the output of {GENERATOR}')
            digests[f'config/{name}.h'] = hashlib.sha256(content).hexdigest()
            header = content.decode()
            source = project(texts[f'{tree}/{unit}'], arch)
            problems += setup_problems(source, header, f'{unit} ({arch})', types)
            entries = header_setup(header)[1]
            dispatched |= {function for _, function, _ in entries}
            kernels |= {kernel for _, _, kernel in entries}
            assignments += len(entries)
        target = record['targets'][platform]
        presented = {name: digest for name, digest in target['presentation_headers'].items() if name.startswith('dispatch/')}
        overlay = hashlib.sha256((ROOT / DISPATCH[platform]['overlay']).read_bytes()).hexdigest()
        if target['rtcd_dispatch'] != dict(DISPATCH[platform], overlay_sha256=overlay, headers=digests) \
                or presented != {f'dispatch/{name}': digest for name, digest in digests.items()}:
            problems.append(f'{platform}: the dispatch record in TRANSLATION.json differs')
        sources = {module: code(text, arch if 'target_arch' in text else None) for module, text in modules.items()}
        if ambiguous := kernel_problems(sources, kernels):
            problems.append(f'{arch}: these kernels are not exactly one function of the crate: {ambiguous[:5]}')
        for module in others:
            find = scalar_aliases if module.startswith('crates/aom/src/simd/') else scalar_uses
            used = sorted(find(sources[module]) & dispatched)
            problems += [f'{module} ({arch}): uses {function}_c directly instead of the dispatched {function}' for function in used]
        # Also in modules without a C unit or a guarded assignment: the CPU detection sets the flags.
        problems += [f'{module} ({arch}): the CPU flags do not all come from types.rs' for module, text in modules.items()
                     if module not in FLAG_MODULES and 'HAS_' in text and not flags_are_shared(project(text, arch))]
        for unit in units:
            rust = unit['rust']
            if rust not in texts or rust.removeprefix(tree + '/') in [unit for unit, _ in RTCD_UNITS.values()]:
                continue
            text = texts[rust]
            if not dispatched & scalar_uses(sources[rust]):
                continue
            for function in bypassed(sources[rust], (ROOT / unit['source']).read_text(), dispatched):
                problems.append(f'{rust} ({arch}): uses {function}_c directly instead of the dispatched {function}')
        counts[arch] = (len(dispatched), assignments)
    # The names of the flags differ between the targets, so one table holds both.
    flags = cpu_flags([flag for header in FLAG_HEADERS.values() for flag in C_FLAG.findall((ROOT / header).read_text())])
    problems += [f'{module}: the AOM_HAS_ flags differ from the C headers' for module, text in modules.items()
                 if 'AOM_HAS_' in text and not named_flags_match(text, flags)]
    if problems:
        raise SystemExit('\n'.join(problems))
    return counts


def write_headers():
    record = json.loads(MANIFEST.read_text())
    for platform in TARGETS:
        target = record['targets'][platform]
        overlay = ROOT / DISPATCH[platform]['overlay']
        target['rtcd_dispatch']['overlay_sha256'] = hashlib.sha256(overlay.read_bytes()).hexdigest()
        for name in RTCD_UNITS:
            content = generated_header(name, platform)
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
