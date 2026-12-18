#!/usr/bin/env python3
"""Validate native root consumers against the identical original C configuration.

Facts that shape the checks:
- Inventory queries use copies of the generated CTest registrations, because
  even CTest's metadata-only mode rewrites `LastTest.log`. Existing actual
  execution logs stay intact.
- Each ordered GoogleTest case's terminal result and dynamic skip are
  compared from the complete logs. Truncated passing JUnit output alone cannot
  establish that inventory. Skip comparisons use case names only; GoogleTest's
  elapsed time is nondeterministic and excluded.
- Each validation attempt preserves its actual XML, complete logs,
  configurations, paired report, and byte products separately; later tests do
  not replace that retained proof. Native target and container configuration
  also have separate Cargo output directories, so building another feature
  profile cannot replace an earlier archive or shared library.
- The sanitizer reference keeps the ordinary original C build as the source of
  the generated profile. Its AddressSanitizer C baseline must equal the
  configuration's libavif compile commands exactly, apart from the two appended
  instrumentation flags, and links the complete instrumented original AOM
  closure (plus the same uninstrumented pinned optional engines when enabled).
  The Rust profile uses separate work and Cargo target directories, and both
  consumer sets link the selected nightly's ASan runtime (on ELF, either
  statically once per executable with no conflicting dynamic ASan library and
  matching GNU ld link-map ownership when present, or dynamically to the exact
  selected `.so`; on Mach-O, dynamically via `LC_LOAD_DYLIB` and `LC_RPATH`).
  Exact bytes, ABI probes, and the shared-library smoke are not repeated under
  instrumentation.
"""
import argparse
import json
from pathlib import Path
import re
import shlex
import subprocess
import shutil
import tempfile

from check_aom_root_linkage import dynamic_info, elf_dynamic_graph
from check_root_profile import ROOT, digest, profile_work, validate_profile
from compare_results import results
import root_variants

SMOKE = ['avif16bittest', 'avifallocationtest', 'avifbasictest', 'avifchangesettingtest',
         'avifcodectest', 'avifdecodetest', 'avifimagetest', 'avifsize0test']
REGRESSION = ['avif16bittest', 'avifaltrtest', 'avifsampletransformtest']


def run(command):
    subprocess.run([str(value) for value in command], cwd=ROOT, check=True)


def inventory(build):
    # Even --show-only rewrites CTest's LastTest.log. Query copies of the exact
    # generated registrations, leaving existing actual execution logs intact.
    with tempfile.TemporaryDirectory(prefix='libavif-root-inventory-') as directory:
        query = Path(directory)
        for source in build.rglob('CTestTestfile.cmake'):
            destination = query / source.relative_to(build)
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, destination)
        record = json.loads(subprocess.check_output(['ctest', '--test-dir', str(query), '--show-only=json-v1'], text=True))
    names = [test['name'] for test in record['tests']]
    if not names or len(names) != len(set(names)):
        raise SystemExit('Missing or duplicate original CTest registrations')
    return names


SANITIZER_FLAGS = {'address': ['-fsanitize=address', '-fno-omit-frame-pointer']}


def library_commands(build, sanitizer=None, units=28):
    """Return each original libavif unit's flags with build-local paths normalized."""
    entries = [entry for entry in json.loads((build / 'compile_commands.json').read_text())
               if 'avif_obj.dir' in entry['command']]
    commands = {}
    for entry in entries:
        flags = [flag.replace(str(build), '<build>') for flag in shlex.split(entry['command'])[1:]]
        if sanitizer:
            # The sanitized reference appends exactly its instrumentation flags
            # to the original C flags; no other preprocessing option may change.
            for flag in SANITIZER_FLAGS[sanitizer]:
                if flags.count(flag) != 1:
                    raise SystemExit(f'The original C unit lacks its exact sanitizer instrumentation: {entry["file"]}')
                flags.remove(flag)
        commands[entry['file']] = flags
    if len(commands) != units or len(entries) != units:
        raise SystemExit(f'The original C reference lacks the complete {units}-unit libavif closure')
    return commands


def symbols(path):
    # Some archive members legitimately define no symbols; inspect the listing.
    result = subprocess.run(['nm', '-A', str(path)], text=True, capture_output=True)
    if not result.stdout:
        raise SystemExit(f'Could not read the symbol table: {path}')
    return result.stdout


def instrumented(path, members=None):
    """Require ASan instrumentation in every selected archive member."""
    listing = symbols(path)
    names = set(re.findall(r'^[^\n]*?\.a:([^:\n]+\.o):', listing, re.M))
    selected = {name for name in names if members is None or name.startswith(members)}
    covered = set(re.findall(r'^[^\n]*?\.a:([^:\n]+\.o):\s+[Uu] _{2,3}asan_init$', listing, re.M))
    return bool(selected) and selected <= covered


def _is_asan_library(name):
    filename = Path(name).name.lower()
    return 'asan' in filename and (
        filename.endswith(('.a', '.so', '.dylib')) or '.so.' in filename
    )


def _archive_path(entry):
    if entry.endswith(')') and '(' in entry:
        return entry.rsplit('(', 1)[0]
    return entry


def gnu_link_map_owners(path):
    """Read GNU ld --cref definition owners and loaded objects."""
    text = Path(path).read_text(errors='surrogateescape')
    if 'Cross Reference Table\n' not in text:
        raise SystemExit(f'GNU consumer ownership requires a link map with --cref: {path}')
    owners, objects = {}, set()
    for line in text.split('Cross Reference Table\n', 1)[1].splitlines():
        if not line:
            continue
        if line[:1].isspace():
            stripped = line.strip()
            if stripped:
                objects.add(stripped)
            continue
        # GNU ld --cref demangles C++ and Rust symbols by default, so the
        # symbol column may contain spaces and parentheses; the defining
        # object or archive(member) path is always the trailing token.
        fields = line.rsplit(None, 1)
        if len(fields) == 2 and fields != ['Symbol', 'File']:
            symbol, owner = fields
            owners[symbol] = owner
            objects.add(owner)
    objects.update(re.findall(r'^LOAD (.+)$', text, re.M))
    return owners, objects


def parse_cmake_cache(cache_text):
    return dict(re.findall(r'^([^#\s:][^\n:]*):[^\n=]+=(.*)$', cache_text, re.M))


def has_debug_symbols(flags):
    return any(flag == '-g' or (flag.startswith('-g') and not flag.startswith('-g0')) for flag in flags)


def verify_c_reference(baseline, port, record, sanitizer=None, generating=None):
    """Verify both C baseline and Rust consumer builds match the profile's C preprocessing."""
    profile = record.get('preprocessing_profile')
    if profile not in ('debug', 'release'):
        raise SystemExit(f'Unsupported preprocessing profile: {profile}')
    expected_build_type = 'Debug' if profile == 'debug' else 'Release'
    units = record['original_translation_units']
    generating = baseline if generating is None else generating

    generating_cache = parse_cmake_cache((generating / 'CMakeCache.txt').read_text())
    baseline_cache = parse_cmake_cache((baseline / 'CMakeCache.txt').read_text())
    port_cache = parse_cmake_cache((port / 'CMakeCache.txt').read_text())

    for label, cache in [('original C reference', generating_cache),
                         ('C baseline', baseline_cache),
                         ('Rust consumer', port_cache)]:
        actual_build_type = cache.get('CMAKE_BUILD_TYPE')
        if actual_build_type != expected_build_type:
            raise SystemExit(
                f'The {label} CMAKE_BUILD_TYPE ({actual_build_type}) '
                f'does not match the {profile} preprocessing profile ({expected_build_type})'
            )
        if '-ffp-contract=off' not in shlex.split(cache.get('CMAKE_C_FLAGS', '')):
            raise SystemExit(f'The {label} lacks the ADR 0024 -ffp-contract=off contract')

    commands = library_commands(generating, units=units)
    debug_symbols = True
    for source, flags in commands.items():
        if '-ffp-contract=off' not in flags or any('rust_archive_anchor' in flag for flag in flags):
            raise SystemExit(f'The original C unit violates the noncontracting C reference contract: {source}')
        if ('-DNDEBUG' in flags) != (profile == 'release'):
            raise SystemExit(
                f'The original C unit preprocessor flags disagree with the {profile} profile (NDEBUG mismatch): {source}'
            )
        unit_debug = has_debug_symbols(flags)
        if profile == 'debug' and not unit_debug:
            raise SystemExit(f'The original C Debug reference unit lacks debug symbols (-g): {source}')
        debug_symbols = debug_symbols and unit_debug

    ref_profile_path = baseline / 'reference-profile.json'
    if ref_profile_path.is_file():
        ref_profile = json.loads(ref_profile_path.read_text())
        if (ref_profile.get('profile') != profile
                or ref_profile.get('cmake_build_type') != expected_build_type
                or ref_profile.get('noncontracting_fp') is not True
                or ref_profile.get('ndebug_defined') != (profile == 'release')
                or ref_profile.get('assertions_enabled') != (profile == 'debug')
                or ref_profile.get('original_translation_units') != units
                or (profile == 'debug' and ref_profile.get('debug_symbols') is not True)):
            raise SystemExit('The C baseline reference-profile.json disagrees with the validated profile')

    return dict(
        preprocessing_profile=profile,
        cmake_build_type=expected_build_type,
        port_cmake_build_type=expected_build_type,
        noncontracting_fp=True,
        ndebug_defined=profile == 'release',
        assertions_enabled=profile == 'debug',
        debug_symbols=debug_symbols,
        original_translation_units=units,
        c_compiler=generating_cache.get('CMAKE_C_COMPILER', ''),
        c_flags=generating_cache.get('CMAKE_C_FLAGS', ''),
        c_flags_profile=generating_cache.get(f'CMAKE_C_FLAGS_{profile.upper()}', ''),
        compile_commands_sha256=digest(generating / 'compile_commands.json'),
        cmake_cache_sha256=digest(generating / 'CMakeCache.txt'),
        port_cmake_cache_sha256=digest(port / 'CMakeCache.txt'),
    )


def verify_isolated_proof(proof, manifest, record, sanitizer=None):
    """Require the isolated Rust build proof to match the manifest and preprocessing profile."""
    if (proof.get('translation_manifest_sha256') != digest(manifest)
            or proof.get('sanitizer') != sanitizer
            or proof.get('profile') != record['preprocessing_profile']
            or proof.get('target') != record['generation_target']
            or proof.get('variant') != record['variant']
            or ('rust_profile' in proof and proof['rust_profile'] != record['preprocessing_profile'])
            or ('debug_assertions' in proof and proof['debug_assertions'] != (record['preprocessing_profile'] == 'debug'))):
        raise SystemExit('The isolated native root build proof differs from the current translation')
    for item in proof['artifacts'].values():
        if digest(Path(item['path'])) != item['sha256']:
            raise SystemExit('The isolated native root artifact changed after its build')


def check_engine_cache(cache_text, variant, dependency_root=None):
    """Verify CMakeCache.txt selects the declared optional engines from build/deps."""
    deps = (Path(dependency_root) if dependency_root is not None else ROOT).resolve() / 'build/deps'
    selected_engines = root_variants.engines(variant)
    settings = parse_cmake_cache(cache_text)
    for engine, setting in root_variants.CMAKE_OPTIONS.items():
        if settings.get(setting) != ('SYSTEM' if engine in selected_engines else 'OFF'):
            raise SystemExit(f'The sanitized consumer engine configuration differs: {setting}')
    for engine, setting in [('rav1e', 'RAV1E_LIBRARY'), ('svt', 'SVT_LIBRARY')]:
        if engine in selected_engines and not Path(settings.get(setting, '/')).resolve().is_relative_to(deps):
            raise SystemExit(f'The sanitized consumer did not link the pinned task-local {engine} build')
    return selected_engines


def runtime_linked(path, runtime=None):
    """Require the selected ASan runtime in an original consumer executable.

    ELF consumers link the selected nightly's static archive once, defining
    `__asan_init` in the executable with no conflicting dynamic ASan library
    in the ELF dynamic dependency graph (and matching GNU ld `--cref` link-map
    ownership when `<exe>.map` exists); if given a shared ELF runtime (`.so`),
    `__asan_init` must be an undefined import and every ASan shared library in
    the ELF dynamic graph must resolve to the exact selected runtime file.
    Mach-O consumers link the nightly's dylib (ADR 0009), so `___asan_init` is
    an undefined import and every Mach-O ASan dylib load command must resolve
    via `LC_RPATH` (or direct path) to the exact selected runtime file.
    """
    if runtime is None:
        return re.search(r'\s[Tt] _{2,3}asan_init$', symbols(path), re.M) is not None
    runtime_path = Path(runtime)
    expected = runtime_path.resolve()
    executable = Path(path).resolve()
    if runtime_path.suffix == '.dylib':
        if re.search(r'\s[Uu] _{2,3}asan_init$', symbols(path), re.M) is None:
            return False
        own_paths, imports = dynamic_info(executable)

        def expand(value):
            directory = str(executable.parent)
            return value.replace('@loader_path', directory).replace('@executable_path', directory)

        search = [expand(value) for value in own_paths]
        asan_imports = [name for name in imports if 'asan' in Path(name).name.lower()]
        if not asan_imports:
            return False
        for name in asan_imports:
            if name.startswith('@rpath/'):
                candidates = [Path(prefix) / name.removeprefix('@rpath/') for prefix in search]
            else:
                candidates = [Path(expand(name))]
            resolved = next((candidate.resolve() for candidate in candidates if candidate.is_file()), None)
            if resolved != expected:
                return False
        return True
    if runtime_path.suffix == '.so' or '.so.' in runtime_path.name:
        if re.search(r'\s[Uu] _{2,3}asan_init$', symbols(path), re.M) is None:
            return False
        graph = elf_dynamic_graph(executable)
        direct_imports = graph.get(str(executable), ())
        if not any('asan' in Path(name).name.lower() for name in direct_imports):
            return False
        asan_deps = [Path(dep).resolve() for dep in graph
                     if Path(dep).resolve() != executable and 'asan' in Path(dep).name.lower()]
        if not asan_deps or any(dep != expected for dep in asan_deps):
            return False
        return True
    if re.search(r'\s[Tt] _{2,3}asan_init$', symbols(path), re.M) is None:
        return False
    graph = elf_dynamic_graph(executable)
    for dep, imports in graph.items():
        if Path(dep).resolve() != executable and 'asan' in Path(dep).name.lower():
            return False
        if any('asan' in Path(name).name.lower() for name in imports):
            return False
    link_map = Path(str(executable) + '.map')
    if link_map.is_file():
        owners, objects = gnu_link_map_owners(link_map)
        owner = owners.get('__asan_init') or owners.get('___asan_init')
        if not owner or not owner.endswith(')') or '(' not in owner:
            return False
        if (link_map.parent / _archive_path(owner)).resolve() != expected:
            return False
        for entry in objects:
            archive = _archive_path(entry)
            if _is_asan_library(archive) and (link_map.parent / archive).resolve() != expected:
                return False
    return True


def consumer_executables(build):
    names = re.findall(r'^build ([^ :]+): C(?:XX)?_EXECUTABLE_LINKER', (build / 'build.ninja').read_text(), re.M)
    if not names:
        raise SystemExit('No original root consumer targets found')
    return [build / name for name in names]


def committed(path):
    """Report whether a regenerated record equals the checked-out commit."""
    relative = str(Path(path).resolve().relative_to(ROOT))
    result = subprocess.run(['git', 'show', f'HEAD:./{relative}'], cwd=ROOT, capture_output=True)
    return result.returncode == 0 and result.stdout == Path(path).read_bytes()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--baseline', type=Path, required=True)
    parser.add_argument('--port', type=Path, required=True)
    parser.add_argument('--root-profile', type=Path,
                        help='Generated profile manifest (optional when using --production on the owned tree)')
    parser.add_argument('--profile', choices=['release', 'debug'], default='release',
                        help='Compilation profile when validating the owned tree without --root-profile')
    parser.add_argument('--variant', default='default',
                        help='Container/codec variant when validating the owned tree without --root-profile')
    parser.add_argument('--aom-reference-build', type=Path, help='Read an existing matching original AOM archive without rebuilding it')
    parser.add_argument('--tier', choices=['smoke', 'regression', 'full'], required=True)
    parser.add_argument('--jobs', type=int, default=2)
    parser.add_argument('--sanitizer', choices=sorted(SANITIZER_FLAGS),
                        help='Compare separately instrumented original C and Rust consumers')
    parser.add_argument('--production', action='store_true',
                        help='Validate consumers of the production package that compiled this native profile')
    parser.add_argument('--reference-baseline', type=Path,
                        help='The ordinary original C build that generated the profile; required with --sanitizer')
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error('--jobs must be positive')
    if bool(args.sanitizer) != bool(args.reference_baseline):
        parser.error('--sanitizer and --reference-baseline must be used together')
    if args.sanitizer and args.tier != 'full':
        parser.error('Sanitizer parity requires the complete original suite')
    if args.sanitizer and args.production and args.root_profile:
        parser.error('Production sanitizer parity is not yet part of the admission evidence')
    if not args.root_profile and not args.production:
        parser.error('--root-profile is required unless validating the owned tree with --production')
    baseline, port = args.baseline.resolve(), args.port.resolve()
    owned_production = args.production and not args.root_profile
    manifest = args.root_profile.resolve() if args.root_profile else None
    if owned_production:
        from root_production import native_target
        target = native_target()
        record = dict(
            generation_target=target,
            preprocessing_profile=args.profile,
            variant=args.variant,
            original_translation_units=len(root_variants.sources(args.variant)),
        )
    else:
        record = json.loads(manifest.read_text())
        validate_profile(manifest, record['generation_target'])
    if args.sanitizer and record['preprocessing_profile'] != 'release':
        parser.error('The sanitizer configuration uses original Release preprocessing')
    generating = args.reference_baseline.resolve() if args.sanitizer else baseline
    if manifest is not None:
        if digest(generating / 'compile_commands.json') != record['original_compile_commands_sha256']:
            raise SystemExit('The original root reference differs from the generated profile compilation database')
        if digest(generating / 'CMakeCache.txt') != record['original_cmake_cache_sha256']:
            raise SystemExit('The original root reference configuration differs from the generated profile')
    c_reference = verify_c_reference(baseline, port, record, sanitizer=args.sanitizer, generating=generating)
    sanitizer_record = None
    if args.sanitizer:
        units = record['original_translation_units']
        if library_commands(baseline, args.sanitizer, units) != library_commands(generating, units=units):
            raise SystemExit('The sanitized original C units differ from the profile\'s original preprocessing')
        from aom_sanitizer import native_runtime
        _, runtime, _ = native_runtime()
        aom_reference = ROOT / f'build/aom-root-asan-reference-{record["generation_target"]}'
        aom_record = json.loads((aom_reference / 'build.json').read_text())
        if (aom_record['original_translation_units'] != 166 or aom_record['sanitizer'] != args.sanitizer
                or aom_record['original_sha256'] != digest(aom_reference / 'libaom.a')
                or aom_record['runtime_sha256'] != digest(runtime)):
            raise SystemExit('The sanitized C baseline lacks the complete instrumented original AOM closure')
        cache = (baseline / 'CMakeCache.txt').read_text()
        if f'LIBAVIF_RS_AOM_REFERENCE_BUILD:UNINITIALIZED={aom_reference}\n' not in cache:
            raise SystemExit('The sanitized C baseline is not linked to the instrumented original AOM closure')
        selected_engines = check_engine_cache(cache, record['variant'])
        check_engine_cache((port / 'CMakeCache.txt').read_text(), record['variant'])
        if runtime.suffix == '.a':
            for label, consumer_cache in [('C baseline', cache), ('Rust consumer', (port / 'CMakeCache.txt').read_text())]:
                settings = dict(re.findall(r'^([^#\s:][^\n:]*):[^\n=]+=(.*)$', consumer_cache, re.M))
                linker_flags = shlex.split(settings.get('CMAKE_EXE_LINKER_FLAGS', ''))
                if str(runtime) not in linker_flags:
                    raise SystemExit(f'The sanitized {label} is not configured to link the selected static ASan runtime')
        sanitizer_record = dict(sanitizer=args.sanitizer, runtime=str(runtime), runtime_sha256=digest(runtime),
                                original_aom_reference_sha256=aom_record['original_sha256'],
                                original_aom_translation_units=166,
                                original_c_flags_match_profile_preprocessing=True,
                                **({'uninstrumented_optional_engines': selected_engines} if selected_engines else {}))
    full = inventory(baseline)
    if full != inventory(port):
        raise SystemExit('The original C/Rust CTest registration inventories differ')
    selected = REGRESSION if args.tier == 'regression' else SMOKE
    expected = full if args.tier == 'full' else selected
    if not set(expected).issubset(full):
        raise SystemExit('The original native reference is missing required smoke registrations')
    production = None
    if owned_production:
        from root_production import verify_owned_build
        production = json.loads((port / 'production-package.json').read_text())
        verify_owned_build(production, record['generation_target'], record['preprocessing_profile'], record['variant'])
        proof = production
    elif args.production:
        from root_production import verify_build
        production = json.loads((port / 'production-package.json').read_text())
        verify_build(production, manifest, record['generation_target'])
        proof = production
    else:
        proof = json.loads((profile_work(record, args.sanitizer) / 'summary.json').read_text())
        verify_isolated_proof(proof, manifest, record, args.sanitizer)
    parent = port / 'root-validation'
    parent.mkdir(exist_ok=True)
    output = Path(tempfile.mkdtemp(prefix=args.tier + '-', dir=parent))
    summary = output / 'summary.json'
    feature = [] if record['variant'] == 'default' else ['--features', root_variants.cargo_features(record['variant'])]
    if not args.sanitizer:
        if owned_production:
            run(['python3', 'tools/check_abi.py', '--build', baseline,
                 '--production', '--profile', record['preprocessing_profile'], *feature])
        else:
            run(['python3', 'tools/check_abi.py', '--build', baseline,
                 '--production-profile' if production else '--root-profile', manifest, *feature])
    archive = Path(proof['artifacts']['libavif.a']['path'])
    if args.sanitizer:
        c_archive = baseline / 'libavif.a'
        # Every workspace codegen unit must be instrumented; the staticlib also
        # contains the precompiled standard library and allocator shim.
        if (not instrumented(
                archive,
                tuple(prefix for name in ['avif', 'aom', 'dav1d', 'sharpyuv']
                      for prefix in (f'{name}.{name}.', f'{name}-')),
            ) or not instrumented(c_archive)
                or not instrumented(aom_reference / 'libaom.a')):
            raise SystemExit('A compared library lacks AddressSanitizer instrumentation')
        executables = {name: consumer_executables(build) for name, build in [('c', baseline), ('rust', port)]}
        if [path.relative_to(baseline) for path in executables['c']] != [path.relative_to(port) for path in executables['rust']]:
            raise SystemExit('The sanitized original C/Rust consumer targets differ')
        for path in executables['c'] + executables['rust']:
            if not runtime_linked(path, runtime):
                raise SystemExit(f'An original consumer does not link the selected ASan runtime: {path}')
        sanitizer_record['instrumented_consumers_each'] = len(executables['c'])
    run(['python3', 'tools/check_aom_root_linkage.py', '--archive', archive, '--consumer-build', port,
         '--reference-build', args.aom_reference_build or ROOT / f'build/aom-native-{record["preprocessing_profile"]}',
         *(['--debug'] if record['preprocessing_profile'] == 'debug' else [])])
    executions = {}
    for implementation, build in [('c', baseline), ('rust', port)]:
        executions[implementation] = output / implementation
        run(['python3', 'tools/run_tests.py', build, '--jobs', args.jobs,
             '--evidence-dir', executions[implementation],
             *(['--tests-regex', '^(' + '|'.join(map(re.escape, selected)) + ')$'] if args.tier != 'full' else [])])
        actual = results(executions[implementation] / 'results.xml')
        if set(actual) != set(expected):
            raise SystemExit('Actual execution does not cover the selected original CTest inventory')
    run(['python3', 'tools/compare_results.py', '--baseline', executions['c'] / 'results.xml',
         '--port', executions['rust'] / 'results.xml', '--report', output / 'parity.json',
         '--baseline-log', executions['c'] / 'LastTest.log', '--port-log', executions['rust'] / 'LastTest.log'])
    # Exact bytes and the shared ABI smoke use the ordinary references; the
    # sanitized comparison executes the complete original suites only.
    for decoder in ([] if args.tier == 'regression' or args.sanitizer else ['default', 'aom']):
        run(['python3', 'tools/differential.py', '--baseline', baseline, '--port', port,
             '--output-dir', output / f'bytes-{decoder}', *(['--decoder-codec', decoder] if decoder != 'default' else [])])
    shared = next(item['path'] for name, item in proof['artifacts'].items() if name.endswith(('.so', '.dylib')))
    if args.tier != 'regression' and not args.sanitizer:
        run(['python3', 'tools/smoke_shared.py', '--library', shared])
    run(['cargo', 'run', '--locked', '-p', 'ferrisma-xtask', '--', 'provenance', '--codec', 'avif', '--tracked'])
    if owned_production:
        verify_owned_build(production, record['generation_target'], record['preprocessing_profile'], record['variant'])
    elif production:
        # Every test above used the recorded production artifacts unchanged.
        verify_build(production, manifest, record['generation_target'])
    snapshots = ({manifest: output / 'configuration/translation.json'} if manifest is not None else {})
    if args.sanitizer:
        snapshots[aom_reference / 'build.json'] = output / 'configuration/aom-asan-reference.json'
        for name in ['CMakeCache.txt', 'compile_commands.json']:
            snapshots[generating / name] = output / 'configuration/reference' / name
    else:
        snapshots[ROOT / (f'build/abi-{"production-" if production else ""}{record["generation_target"]}-'
                          f'{record["preprocessing_profile"]}-{record["variant"]}/summary.json')] = output / 'configuration/abi.json'
    if production:
        snapshots[port / 'production-package.json'] = output / 'configuration/production-package.json'
    for implementation, build in [('c', baseline), ('rust', port)]:
        for name in ['CMakeCache.txt', 'compile_commands.json']:
            snapshots[build / name] = output / 'configuration' / implementation / name
    if (baseline / 'reference-profile.json').is_file():
        snapshots[baseline / 'reference-profile.json'] = output / 'configuration/c/reference-profile.json'
    snapshots[port / 'aom-root-linkage.json'] = output / 'configuration/linkage.json'
    for source, destination in snapshots.items():
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, destination)
    evidence = [path for path in output.rglob('*') if path.is_file()]
    summary.write_text(json.dumps(dict(target=record['generation_target'], profile=record['preprocessing_profile'],
        variant=record['variant'], tier=args.tier, complete_original_root_suite=args.tier == 'full',
        c_reference=c_reference,
        **({'sanitizer_parity': sanitizer_record} if sanitizer_record else {}),
        all_features_acceptance_claimed=False, production_target_admission_claimed=False,
        **({'production_package': (
            dict(package='ferrisma-libavif', rust_profile=production['rust_profile'],
                 debug_assertions=production['debug_assertions'],
                 libavif_c_assertions=production['libavif_c_assertions'],
                 owned_tree=production['owned_tree'])
            if owned_production else
            dict(package='ferrisma-libavif', rust_profile=production['rust_profile'],
                 debug_assertions=production['debug_assertions'],
                 compiled_profile=production['root_profile'],
                 committed_profile_manifest_reproduced=committed(manifest),
                 committed_profile_sources_reproduced=all(
                     committed(ROOT / name) for name in
                     [unit['rust'] for unit in record['units']] + [record['selector']])))}
           if production else {}),
        original_ctest_registrations=len(full), executed_ctest_registrations=len(expected),
        configuration_origins={str(destination.relative_to(output)): str(source.relative_to(ROOT))
                               for source, destination in snapshots.items()},
        artifacts=proof['artifacts'], evidence={str(path.relative_to(ROOT)): digest(path) for path in evidence}), indent=2) + '\n')
    print(f'Native root {"production " if production else ""}{args.tier}{" " + args.sanitizer if args.sanitizer else ""} validation passed; {len(expected)}/{len(full)} original registrations; {summary}')


if __name__ == '__main__':
    main()
