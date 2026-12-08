#!/usr/bin/env python3
"""Compare named, anonymous, and bitfield dav1d record layouts with original Clang."""
import json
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
)

ROOT = Path(__file__).resolve().parents[1]


def main():
    build = ROOT / 'build/dav1d-reference-debug'
    entries = [e for e in json.loads((build / 'compile_commands.json').read_text())
               if e['output'].startswith('src/libdav1d')]
    work = ROOT / 'build/dav1d-abi'
    work.mkdir(exist_ok=True)
    expected, rust, excluded = [], [], []
    record_count = anonymous_records = bitfield_records = bitfield_checks = 0
    bf_counter = [0]
    for index, entry in enumerate(entries):
        rust.append(f'fn probe_{index}() {{')
        group = 'b8' if 'bitdepth_8.' in entry['output'] else 'b16' if 'bitdepth_16.' in entry['output'] else 'common'
        source = (Path(entry['directory']) / entry['file']).resolve()
        module = 'dav1d::' + group + '::r#' + ('decoder' if source.stem == 'lib' else source.stem)
        translated = (ROOT / 'crates/dav1d/src' / ('linux' if sys.platform == 'linux' else '') / group / source.with_suffix('.rs').name).read_text()
        rust_records = parse_rust_records(translated, ignore_field_prefixes=('__dav1d_align_',))
        rust_statics = parse_rust_statics(translated)
        flags = compiler_flags(entry)
        ast = json.loads(subprocess.check_output(flags + ['-Xclang', '-ast-dump=json', '-fsyntax-only', source],
                                                 cwd=entry['directory'], stderr=subprocess.PIPE))
        ast_index = index_ast(ast)
        resolved = resolve_records(rust_records, ast_index, rust_statics=rust_statics)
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
                symbol_name='dav1d_abi_values',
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
