#!/usr/bin/env python3
"""Compare named, anonymous, and bitfield aom record layouts with original Clang."""
import argparse
import json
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
    parse_rust_records,
    parse_rust_statics,
    resolve_records,
)
import aom_manifest
from aom_platform_projection import ARCHES, project

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--release', action='store_true')
    args = parser.parse_args()
    profile = 'release' if args.release else 'debug'
    platform = 'linux' if sys.platform == 'linux' else 'macos'
    build = ROOT / f'build/aom-native-{profile}'
    entries = json.loads((build / 'library-compile-commands.json').read_text())
    manifest = aom_manifest.view(platform, profile)['units']
    work = ROOT / f'build/aom-abi-{profile}'
    work.mkdir(exist_ok=True)
    expected, rust, excluded = [], [], []
    record_count = anonymous_records = bitfield_records = bitfield_checks = 0
    bf_counter = [0]
    for index, entry in enumerate(entries):
        rust.append(f'fn probe_{index}() {{')
        source = Path(entry['file'])
        unit = manifest[index]
        relative = Path(unit['rust']).relative_to(aom_manifest.TREE).with_suffix('')
        module = 'aom::' + '__'.join(relative.parts)
        # The one tree as this target and profile compile it (codec ADR 0063):
        # the other target's items and, in Release, Debug-only fields removed.
        translated = project((ROOT / unit['rust']).read_text(), ARCHES[platform])
        if args.release:
            translated = re.sub(r'\n *#\[cfg\(debug_assertions\)\]\n *pub \w+: [^\n]*', '', translated)
            translated = re.sub(r'#\[cfg\(debug_assertions\)\]\n(?:#\[[^\n]*\]\n)*pub (?:struct|union) \w+ \{.*?\n\}\n',
                                '', translated, flags=re.S)
        rust_records = parse_rust_records(translated, ignore_field_prefixes=('__aom_align_',))
        rust_statics = parse_rust_statics(translated)
        flags = compiler_flags(entry)
        ast = json.loads(subprocess.check_output(flags + ['-Xclang', '-ast-dump=json', '-fsyntax-only', source],
                                                 cwd=entry['directory'], stderr=subprocess.PIPE))
        ast_index = index_ast(ast)
        resolved = resolve_records(rust_records, ast_index, rust_statics=rust_statics, allow_renamed_0=True)
        plan = build_unit_probes(
            module=module,
            unit_label=module,
            rust_records=rust_records,
            resolved_map=resolved,
            ast_index=ast_index,
            layout_dump_loader=lambda force_types, f=flags, s=source, d=entry['directory']: dump_record_layouts(f, s, d, force_types),
            complete_layout_dump_loader=lambda f=flags, s=source, d=entry['directory']: dump_record_layouts(f, s, d, complete=True),
            bf_counter=bf_counter,
        )
        excluded.extend(plan['skipped'])
        record_count += plan['checked_records']
        anonymous_records += plan['anonymous_records']
        bitfield_records += plan['bitfield_records']
        scalar_values, bitfield_results = [], []
        if plan['c_values'] or plan['bitfield_cases']:
            scalar_values, bitfield_results = evaluate_c_probes(
                flags=flags,
                source=source,
                cwd=entry['directory'],
                probe_c_path=work / f'probe-{index}.c',
                probe_ir_path=work / f'probe-{index}.ll',
                symbol_name='aom_abi_values',
                c_values=plan['c_values'],
                bitfield_cases=plan['bitfield_cases'],
            )
        unit_expected, unit_rust, unit_bf_checks = emit_rust_unit_checks(
            plan['c_scalar_checks'], scalar_values, plan['direct_checks'], bitfield_results
        )
        expected.extend(unit_expected)
        bitfield_checks += unit_bf_checks
        rust.extend(unit_rust)
        rust.append('}')
    rust.append('fn main() {' + ''.join(f'probe_{index}();' for index in range(len(entries))) + '}')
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
        'record_instances': record_count,
        'anonymous_records': anonymous_records,
        'bitfield_records': bitfield_records,
        'bitfield_checks': bitfield_checks,
        'checks': len(expected),
        'differences': differences,
        'excluded': excluded,
    }
    (work / 'summary.json').write_text(json.dumps(report, indent=2) + '\n')
    print(f'{record_count} records ({anonymous_records} anonymous, {bitfield_records} bitfield), '
          f'{len(expected)} layout checks, {len(differences)} differences, {len(excluded)} excluded')
    if differences:
        raise SystemExit('\n'.join(differences[:100]))


if __name__ == '__main__':
    main()
