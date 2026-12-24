#!/usr/bin/env python3
"""Compare named, anonymous, and bitfield dav1d record layouts with original Clang.

The shared records of `types.rs`, `b8/types.rs`, and `b16/types.rs` are probed in
every C unit that defines them, the depth-dependent ones in the units of their
bit depth, and at least one unit must define each. Records that only one unit
uses are probed in that unit. A record whose fields cannot be matched with C fails
the check.
"""
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import sys

from abi_probe import (
    build_unit_probes,
    compiler_flags,
    dump_record_layouts,
    emit_rust_unit_checks,
    evaluate_c_probes,
    index_ast,
    parse_rust_records,
    parse_rust_statics,
    resolve_records,
    unwrap_rust_type,
    walk,
)

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / 'crates/dav1d/src'
# Records of the port alone. C has one `Dav1dDSPContext` whose function types
# differ by unit, and `void *` for the pixel pointers. The size of either shows
# in the offsets of the C records that contain it.
PORT_RECORDS = {'BitDepthPtr', 'Dav1dDSPTables'}


def shared_records_in_unit(shared, ast, ast_index):
    """Return the shared records the C unit defines completely, with their nested records.

    A nested record that has a name in Rust alone follows its enclosing record;
    one that C only declares in this unit does not.
    """
    in_c = set(ast_index['tags']) | {
        name for name, alias in ast_index['aliases'].items()
        if any((sub.get('decl', {}).get('id') or sub.get('ownedTagDecl', {}).get('id')) in ast_index['by_id']
               for sub in walk(alias))}
    by_name = {record.name: record for record in shared}
    declared = {node.get('name') for node in walk(ast) if node.get('kind') in ('RecordDecl', 'TypedefDecl')}
    known = {name for name in by_name if name in in_c}
    pending = list(known)
    while pending:
        for field in by_name[pending.pop()].regular_fields():
            target, _ = unwrap_rust_type(field.ty)
            if target in by_name and target not in known | declared:
                known.add(target)
                pending.append(target)
    return [record for record in shared if record.name in known]


def parse_types(module):
    path = SRC / Path(*module.split('::')[1:]).with_suffix('.rs')
    return [record for record in parse_rust_records(path.read_text(), ignore_field_prefixes=('__dav1d_align_',))
            if record.name not in PORT_RECORDS]


def probe_unit(index, entry, shared, work):
    """Probe one C unit against its own Rust records and the shared ones it defines."""
    group = 'b8' if 'bitdepth_8.' in entry['output'] else 'b16' if 'bitdepth_16.' in entry['output'] else 'common'
    source = (Path(entry['directory']) / entry['file']).resolve()
    unit = 'dav1d::' + group + '::r#' + ('decoder' if source.stem == 'lib' else source.stem)
    translated = (SRC / group / source.with_suffix('.rs').name).read_text()
    flags = compiler_flags(entry)
    ast = json.loads(subprocess.check_output(flags + ['-Xclang', '-ast-dump=json', '-fsyntax-only', source],
                                             cwd=entry['directory'], stderr=subprocess.PIPE))
    ast_index = index_ast(ast)
    parts = [(unit, unit, parse_rust_records(translated, ignore_field_prefixes=('__dav1d_align_',)),
              parse_rust_statics(translated))]
    probed = []
    for module in ('dav1d::types', f'dav1d::{group}::types'):
        if module in shared:
            here = shared_records_in_unit(shared[module], ast, ast_index)
            probed.extend((module, record.name) for record in here)
            parts.append((module, f'{module} in {unit}', here, {}))
    result = Counter()
    expected, rust, functions, excluded = [], [], [], []
    bf_counter = [0]
    for part, (module, label, rust_records, rust_statics) in enumerate(parts):
        if not rust_records:
            continue
        plan = build_unit_probes(
            module=module,
            unit_label=label,
            rust_records=rust_records,
            resolved_map=resolve_records(rust_records, ast_index, rust_statics=rust_statics),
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
                symbol_name='dav1d_abi_values',
                c_values=plan['c_values'],
                bitfield_cases=plan['bitfield_cases'],
            )
        part_expected, part_rust, part_bf_checks = emit_rust_unit_checks(
            plan['c_scalar_checks'], scalar_values, plan['direct_checks'], bitfield_results
        )
        expected.extend(part_expected)
        result['bitfield_checks'] += part_bf_checks
        # One function per part: each declares the same constants.
        functions.append(f'probe_{index}_{part}')
        rust.extend([f'fn probe_{index}_{part}() {{', *part_rust, '}'])
    return result, expected, rust, functions, excluded, probed


def main():
    build = ROOT / 'build/dav1d-reference-debug'
    entries = [e for e in json.loads((build / 'compile_commands.json').read_text())
               if e['output'].startswith('src/libdav1d')]
    work = ROOT / 'build/dav1d-abi'
    work.mkdir(exist_ok=True)
    shared = {module: parse_types(module) for module in ('dav1d::types', 'dav1d::b8::types', 'dav1d::b16::types')}
    with ThreadPoolExecutor(max_workers=min(8, os.cpu_count() or 1)) as pool:
        units = list(pool.map(lambda item: probe_unit(*item, shared, work), enumerate(entries)))
    totals = sum((unit[0] for unit in units), Counter())
    expected, rust, functions, excluded, probed = ([item for unit in units for item in unit[i]] for i in range(1, 6))
    missing = sorted({f'{module}::{record.name}' for module, records in shared.items() for record in records}
                     - {f'{module}::{name}' for module, name in probed})
    if missing:
        raise SystemExit(f"No C unit defines these records: {', '.join(missing)}")
    # An excluded record has no field offsets checked, so it does not count as probed.
    if excluded:
        raise SystemExit('Records without a complete layout check:\n' + '\n'.join(excluded))
    rust.append('fn main() {' + ''.join(f'{name}();' for name in functions) + '}')
    (work / 'probe.rs').write_text('\n'.join(rust) + '\n')
    # The workspace's dev setting for dav1d's fearless_simd kernels (root
    # Cargo.toml): unoptimized they need megabyte stack frames.
    (work / 'Cargo.toml').write_text('[package]\nname="dav1d-abi-probe"\nversion="0.0.0"\nedition="2021"\n[workspace]\n[[bin]]\nname="probe"\npath="probe.rs"\n[dependencies]\n'
        + f'dav1d={{package="ferrisma-dav1d",path={json.dumps(str(ROOT / "crates/dav1d"))}}}\n'
        + '[profile.dev.package.ferrisma-dav1d-kernels]\nopt-level=1\ndebug="line-tables-only"\n[profile.dev.package.fearless_simd]\nopt-level=1\ndebug="line-tables-only"\n')
    actual = [int(line) for line in subprocess.check_output(['cargo', 'run', '--offline', '--quiet', '--manifest-path', work / 'Cargo.toml',
                                                           '--target-dir', ROOT / 'target/dav1d-abi'], text=True).splitlines()]
    if len(actual) != len(expected):
        raise SystemExit('Different ABI check inventories')
    differences = [f'{name}: C={value}, Rust={other}' for (name, value), other in zip(expected, actual) if value != other]
    report = {
        'record_instances': totals['checked_records'],
        'anonymous_records': totals['anonymous_records'],
        'bitfield_records': totals['bitfield_records'],
        'bitfield_checks': totals['bitfield_checks'],
        'checks': len(expected),
        'differences': differences,
    }
    (work / 'summary.json').write_text(json.dumps(report, indent=2) + '\n')
    print(f"{totals['checked_records']} records ({totals['anonymous_records']} anonymous, {totals['bitfield_records']} bitfield), "
          f'{len(expected)} layout checks, {len(differences)} differences')
    if differences:
        raise SystemExit('\n'.join(differences[:100]))


if __name__ == '__main__':
    main()
