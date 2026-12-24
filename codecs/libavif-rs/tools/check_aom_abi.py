#!/usr/bin/env python3
"""Compare named, anonymous, and bitfield aom record layouts with original Clang.

The shared records of `types.rs` are probed in every C unit that defines them,
those of `av1/encoder/types.rs` and `av1/decoder/types.rs` in the units of the
encoder and of the decoder, and at least one unit must define each. Records that
only one unit uses are probed in that unit. A record whose fields cannot be
matched with C fails the check, and so does one that no C unit is compared with:
in a module without a C unit, or without plain `pub` visibility.
"""
import argparse
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import json
import os
from pathlib import Path
import re
import subprocess
import sys

from abi_probe import (
    build_unit_probes,
    compiler_flags,
    dump_record_layouts,
    emit_rust_unit_checks,
    evaluate_c_probes,
    index_ast,
    pair_units,
    parse_rust_records,
    parse_rust_statics,
    resolve_records,
    shared_records_in_unit,
)
import aom_manifest
from aom_platform_projection import ARCHES, project
from check_aom_dispatch import clean

ROOT = Path(__file__).resolve().parents[1]
# The shared modules and the source paths of the C units whose headers they follow.
SHARED = {
    'types': '',
    'av1/encoder/types': r'av1/(?:encoder/|av1_cx_iface)',
    'av1/decoder/types': r'av1/(?:decoder/|av1_dx_iface)',
}
# Records that have another name than in C.
C_NAMES = {'VectorIterator': 'Iterator'}
# `union` is a name elsewhere, so what follows decides.
RECORD = re.compile(r'\b(?:struct\s+(\w+)|union\s+(\w+)\s*[<{])')
# The body of one record, not one that goes on into the next item.
WHOLE_BODY = re.compile(r'[^{}]*(?:\{[^{}]*\}[^{}]*)*')
# Records without a C layout to compare: the thread handle of the Rust platform
# layer, and the codec state that `aom_codec.h` only declares.
NOT_IN_C = {'aom::aom_util::aom_thread::ferrisma_pthread', 'aom::types::aom_codec_alg_priv'}


def module_path(relative):
    """The Rust module of a source file below the libaom tree."""
    parts = Path(relative).with_suffix('').parts
    return '::'.join(('aom', *(('aom', *parts[2:]) if parts[:2] == ('aom', 'src') else parts)))


def translated_source(path, platform, release):
    """The one tree as this target and profile compile it (codec ADR 0063).

    The other target's items and, in Release, Debug-only fields are removed.
    """
    text = project(path.read_text(), ARCHES[platform])
    if release:
        text = re.sub(r'\n *#\[cfg\(debug_assertions\)\]\n *pub \w+: [^\n]*', '', text)
        text = re.sub(r'#\[cfg\(debug_assertions\)\]\n(?:#\[[^\n]*\]\n)*pub (?:struct|union) \w+ \{.*?\n\}\n',
                      '', text, flags=re.S)
    return text


def built_source(source, build):
    """The file that the C build compiles for a recorded source; the build directory has the generated ones."""
    for recorded, directory in (('upstream/aom/', ROOT / 'build/aom-native-source'),
                                ('crates/aom/reference/one-source/generated/', build)):
        if source.startswith(recorded):
            return (directory / source.removeprefix(recorded)).resolve()
    raise SystemExit(f'Unknown source in TRANSLATION.json: {source}')


def parse_records(text):
    return parse_rust_records(text, ignore_field_prefixes=('__aom_align_',))


def unprobed_records(sources, probed_modules):
    """The records that are compared with no C unit, whatever their visibility.

    They are in a module without a C unit, such as one for the tables of a
    header, or written in a form that `parse_records` does not read.
    """
    unprobed = []
    for relative, text in sources.items():
        module = module_path(relative)
        text = clean(text, literals=True)
        declared = Counter(match[1] or match[2] for match in RECORD.finditer(text))
        if module in probed_modules:
            # A record in one line reads as one that goes on to the end of the next item.
            declared -= Counter(record.name for record in parse_records(text)
                                if WHOLE_BODY.fullmatch(record.body))
        unprobed.extend(f'{module}::{name}' for name in declared)
    return sorted(set(unprobed) - NOT_IN_C)


def without_repeats(items, seen, key=lambda item: item):
    """Drop the checks of shared records that an earlier unit has made with the same C value.

    A unit whose C layout differs has another value, so its check stays and fails.
    """
    new = [item for item in items if key(item) not in seen]
    seen.update(map(key, new))
    return new


def probe_unit(job):
    """Evaluate the C layouts of one unit: its own records and the shared ones it defines."""
    index, entry, unit, shared, platform, release, work = job
    source = Path(entry['file'])
    relative = Path(unit['rust']).relative_to(aom_manifest.TREE)
    module = module_path(relative)
    translated = translated_source(ROOT / unit['rust'], platform, release)
    flags = compiler_flags(entry)
    ast = json.loads(subprocess.check_output(flags + ['-Xclang', '-ast-dump=json', '-fsyntax-only', source],
                                             cwd=entry['directory'], stderr=subprocess.PIPE))
    ast_index = index_ast(ast)
    parts = [(module, module, parse_records(translated), parse_rust_statics(translated))]
    probed = []
    for path, units in SHARED.items():
        if re.match(units, relative.as_posix()):
            shared_module = module_path(path)
            here = shared_records_in_unit(shared[path], ast, ast_index, C_NAMES)
            probed.extend((path, record.name) for record in here)
            parts.append((shared_module, f'{shared_module} in {module}', here, {}))
    result = Counter()
    checks, excluded = [], []
    bf_counter = [0]
    for part, (part_module, label, rust_records, rust_statics) in enumerate(parts):
        if not rust_records:
            continue
        plan = build_unit_probes(
            module=part_module,
            unit_label=label,
            rust_records=rust_records,
            resolved_map=resolve_records(rust_records, ast_index, rust_statics=rust_statics, c_names=C_NAMES),
            ast_index=ast_index,
            layout_dump_loader=lambda force_types: dump_record_layouts(flags, source, entry['directory'], force_types),
            complete_layout_dump_loader=lambda: dump_record_layouts(flags, source, entry['directory'], complete=True),
            bf_counter=bf_counter,
        )
        excluded.extend(plan['skipped'])
        for key in ('checked_records', 'anonymous_records', 'bitfield_records'):
            result[key] += plan[key]
        scalar_values, bitfield_results = [], []
        if plan['c_values'] or plan['bitfield_cases']:
            scalar_values, bitfield_results = evaluate_c_probes(
                flags=flags,
                source=source,
                cwd=entry['directory'],
                probe_c_path=work / f'probe-{index}-{part}.c',
                probe_ir_path=work / f'probe-{index}-{part}.ll',
                symbol_name='aom_abi_values',
                c_values=plan['c_values'],
                bitfield_cases=plan['bitfield_cases'],
            )
        result['compared_values'] += len(scalar_values) + len(plan['direct_checks'])
        checks.append((f'probe_{index}_{part}', list(zip(plan['c_scalar_checks'], scalar_values)),
                       plan['direct_checks'], bitfield_results))
    return result, checks, excluded, probed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--release', action='store_true')
    args = parser.parse_args()
    profile = 'release' if args.release else 'debug'
    platform = 'linux' if sys.platform == 'linux' else 'macos'
    build = ROOT / f'build/aom-native-{profile}'
    entries = json.loads((build / 'library-compile-commands.json').read_text())
    units = aom_manifest.view(platform, profile)['units']
    work = ROOT / f'build/aom-abi-{profile}'
    work.mkdir(exist_ok=True)
    tree = ROOT / aom_manifest.TREE
    unprobed = unprobed_records(
        {path.relative_to(tree): translated_source(path, platform, args.release) for path in tree.rglob('*.rs')},
        {module_path(path) for path in SHARED}
        | {module_path(Path(unit['rust']).relative_to(aom_manifest.TREE)) for unit in units})
    if unprobed:
        raise SystemExit(f"No C unit is compared with these records: {', '.join(unprobed)}")
    shared = {path: parse_records(translated_source(ROOT / aom_manifest.TREE / f'{path}.rs', platform, args.release))
              for path in SHARED}
    pairs = pair_units([((Path(entry['directory']) / entry['file']).resolve(), entry) for entry in entries],
                       [(built_source(unit['source'], build), unit) for unit in units])
    jobs = [(index, entry, unit, shared, platform, args.release, work) for index, (entry, unit) in enumerate(pairs)]
    # Processes, because reading Clang's JSON syntax trees keeps the interpreter busy.
    with ProcessPoolExecutor(max_workers=min(8, os.cpu_count() or 1)) as pool:
        units = list(pool.map(probe_unit, jobs))
    totals = sum((unit[0] for unit in units), Counter())
    checks, excluded, probed = ([item for unit in units for item in unit[i]] for i in range(1, 4))
    missing = sorted({f'{module_path(path)}::{record.name}' for path, records in shared.items() for record in records}
                     - {f'{module_path(path)}::{name}' for path, name in probed})
    if missing:
        raise SystemExit(f"No C unit defines these records: {', '.join(missing)}")
    # An excluded record has no field offsets checked, so it does not count as probed.
    if excluded:
        raise SystemExit('Records without a complete layout check:\n' + '\n'.join(sorted(set(excluded))))
    expected, rust, functions, seen = [], [], [], set()
    for function, scalars, direct, bitfields in checks:
        scalars = without_repeats(scalars, seen)
        part_expected, part_rust, part_bf_checks = emit_rust_unit_checks(
            [check for check, _ in scalars],
            [value for _, value in scalars],
            without_repeats(direct, seen),
            without_repeats(bitfields, seen, lambda item: (item[0].label, item[0].span_start, tuple(item[1]), item[2])),
        )
        expected.extend(part_expected)
        totals['bitfield_checks'] += part_bf_checks
        # One function per part: each declares the same constants.
        functions.append(function)
        rust.extend([f'fn {function}() {{', *part_rust, '}'])
    rust.append('fn main() {' + ''.join(f'{name}();' for name in functions) + '}')
    (work / 'probe.rs').write_text('\n'.join(rust) + '\n')
    (work / 'Cargo.toml').write_text('[package]\nname="aom-abi-probe"\nversion="0.0.0"\nedition="2021"\n[workspace]\n[profile.dev]\noverflow-checks=false\n[profile.release]\noverflow-checks=false\n[[bin]]\nname="probe"\npath="probe.rs"\n[dependencies]\n'
        + f'aom={{package="ferrisma-libaom",path={json.dumps(str(ROOT / "crates/aom"))}}}\n')
    command = ['cargo', 'run', '--offline', '--quiet', '--manifest-path', work / 'Cargo.toml',
               '--target-dir', ROOT / 'target/aom-abi']
    if args.release:
        command.append('--release')
    actual = [int(line) for line in subprocess.check_output(command, text=True).splitlines()]
    if len(actual) != len(expected):
        raise SystemExit('Different ABI check inventories')
    differences = [f'{name}: C={value}, Rust={other}' for (name, value), other in zip(expected, actual) if value != other]
    report = {
        'record_instances': totals['checked_records'],
        'anonymous_records': totals['anonymous_records'],
        'bitfield_records': totals['bitfield_records'],
        'compared_values': totals['compared_values'],
        'bitfield_checks': totals['bitfield_checks'],
        'checks': len(expected),
        'differences': differences,
    }
    (work / 'summary.json').write_text(json.dumps(report, indent=2) + '\n')
    print(f"{totals['checked_records']} records ({totals['anonymous_records']} anonymous, {totals['bitfield_records']} bitfield), "
          f"{totals['compared_values']} C values, {len(expected)} distinct layout checks, {len(differences)} differences")
    if differences:
        raise SystemExit('\n'.join(differences[:100]))


if __name__ == '__main__':
    main()
