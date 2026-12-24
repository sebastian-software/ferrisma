#!/usr/bin/env python3
"""Reject incomplete and mismatched root validation evidence."""
import json
from pathlib import Path
import platform
import shlex
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

REPOSITORY = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPOSITORY / 'tools'))
import build as root_build
import build_root_references as reference
import check_aom_root_linkage as linkage
import root_pipeline as pipeline
import root_production
import validate_root_profile as validator
import root_variants


class CTestInventoryGuards(unittest.TestCase):
    def test_metadata_query_preserves_actual_execution_logs(self):
        with tempfile.TemporaryDirectory() as directory:
            build = Path(directory).resolve()
            (build / 'CTestTestfile.cmake').write_text('add_test(original_case "cmake" "-E" "true")\n')
            log = build / 'Testing/Temporary/LastTest.log'
            log.parent.mkdir(parents=True)
            original = b'Preserved original execution evidence\x00\xff\n'
            log.write_bytes(original)
            self.assertEqual(validator.inventory(build), ['original_case'])
            self.assertEqual(log.read_bytes(), original)


class ElfRuntimeGuards(unittest.TestCase):
    def graph(self, native=False, missing=False):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            binary, dependency = root / 'avifenc', root / 'libretained.so'
            loader = root / 'ld-linux-x86-64.so.2'
            binary.touch()
            dependency.touch()
            loader.touch()

            def output(command, **kwargs):
                if command[0] == 'ldd':
                    return f'libretained.so => {dependency} (0x1)\n  {loader} (0x2)\n'
                name = 'libaom.so.3' if native else 'libmissing.so' if missing else None
                if str(command[-1]) == str(binary):
                    name = 'libretained.so'
                elif str(command[-1]) == str(dependency) and name is None:
                    name = loader.name
                return '' if name is None else f' (NEEDED) Shared library: [{name}]\n'

            with patch.object(linkage.subprocess, 'check_output', side_effect=output):
                return linkage.elf_dynamic_graph(binary)

    def test_runtime_proof_includes_transitive_elf_objects(self):
        self.assertEqual(len(self.graph()), 3)

    def test_transitive_native_codec_is_rejected(self):
        with self.assertRaisesRegex(SystemExit, 'Native default implementation'):
            self.graph(native=True)

    def test_unresolved_transitive_runtime_cannot_be_omitted(self):
        with self.assertRaisesRegex(SystemExit, 'Unresolved ELF DT_NEEDED'):
            self.graph(missing=True)


class ScalarReferenceGuards(unittest.TestCase):
    entry = dict(command='clang -DHAVE_CONFIG_H -mno-sse2 -msse2 -o dsp.o -c /original/sharpyuv_dsp.c',
                 file='/original/sharpyuv_dsp.c', directory='/original')

    def macros(self, definitions):
        result = subprocess.CompletedProcess([], 0, stdout=definitions, stderr='')
        with patch.object(reference.subprocess, 'run', return_value=result):
            return reference.scalar_macros(self.entry)

    def test_scalar_dsp_can_retain_the_required_x86_64_compiler_abi(self):
        self.macros('#define HAVE_CONFIG_H 1\n#define __SSE2__ 1\n')

    def test_a_defined_zero_dsp_macro_still_enables_original_ifdef_code(self):
        with self.assertRaises(SystemExit):
            self.macros('#define HAVE_CONFIG_H 1\n#define WEBP_HAVE_SSE2 0\n')

    def test_each_manual_dsp_path_is_rejected(self):
        for suffix in ['SSE2', 'SSE41', 'AVX2', 'NEON', 'MIPS32', 'MIPS_DSP_R2', 'MSA']:
            with self.subTest(suffix=suffix), self.assertRaises(SystemExit):
                self.macros('#define HAVE_CONFIG_H 1\n#define WEBP_USE_' + suffix + ' 1\n')

    def test_missing_generated_configuration_is_rejected(self):
        with self.assertRaises(SystemExit):
            self.macros('#define __SSE2__ 1\n')


class RootReferenceGuards(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)

    def test_original_c_profile_mismatch_is_rejected_by_build_cli(self):
        target = 'aarch64-apple-darwin' if platform.system() == 'Darwin' else 'x86_64-unknown-linux-gnu'
        (self.root / 'reference-profile.json').write_text(json.dumps(dict(
            target=target, profile='release', original_dav1d_units=51, original_sharpyuv_units=7)))
        result = subprocess.run([sys.executable, str(REPOSITORY / 'tools/build.py'), 'baseline',
                                 '--debug', '--upstream-debug', '--root-references', str(self.root)],
                                cwd=REPOSITORY, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('different target, C profile, or source closure', result.stdout + result.stderr)


class RootConfigurationGuards(unittest.TestCase):
    def test_container_names_keep_their_existing_closure(self):
        for variant in ['default', 'mini', 'extended-pixi', 'mini-extended-pixi']:
            with self.subTest(variant=variant):
                self.assertEqual(len(root_variants.sources(variant)), 28)
                self.assertEqual(root_variants.name(root_variants.features(variant)), variant)

    def test_external_libyuv_replaces_only_the_bundled_scaler(self):
        sources = root_variants.sources('libyuv')
        self.assertEqual(len(sources), 23)
        self.assertFalse(any('/third_party/libyuv/' in source for source in sources))
        self.assertIn('upstream/libavif/src/reformat_libyuv.c', sources)

    def test_each_selected_adapter_is_an_original_unit(self):
        sources = root_variants.sources('mini-extended-pixi-libgav1-rav1e-svt-libyuv')
        self.assertEqual(len(sources), 26)
        for adapter in ['codec_libgav1', 'codec_rav1e', 'codec_svt']:
            self.assertIn(f'upstream/libavif/src/{adapter}.c', sources)
            self.assertTrue((REPOSITORY / f'upstream/libavif/src/{adapter}.c').is_file())
        self.assertEqual(root_variants.cargo_features('libgav1-rav1e-svt-libyuv'), 'libgav1,rav1e,svt,libyuv')

    def test_avm_reordered_and_unknown_names_are_rejected(self):
        for variant in ['avm', 'libgav1-avm', 'svt-rav1e', 'extended-pixi-mini', 'libyuv-', 'mini-mini', '']:
            with self.subTest(variant=variant), self.assertRaises(ValueError):
                root_variants.features(variant)

    def test_pipeline_accepts_sanitized_optional_engines_and_plans_commands(self):
        for variant, expected_features, expected_engines in [
            ('libgav1-rav1e-svt-libyuv',
             ['--libgav1', '--rav1e', '--svt', '--libyuv'],
             ['--libgav1', '--rav1e', '--svt', '--libyuv']),
            ('mini-extended-pixi-libgav1-rav1e-svt-libyuv',
             ['--mini', '--extended-pixi', '--libgav1', '--rav1e', '--svt', '--libyuv'],
             ['--libgav1', '--rav1e', '--svt', '--libyuv']),
            ('libgav1', ['--libgav1'], ['--libgav1']),
        ]:
            for system, machine, native, triple in [
                ('Linux', 'x86_64', 'linux', 'x86_64-unknown-linux-gnu'),
                ('Darwin', 'arm64', 'macos', 'aarch64-apple-darwin'),
            ]:
                with self.subTest(variant=variant, native=native):
                    args, selected, engines, resolved_native, resolved_triple = pipeline.parse_args(
                        ['--phase', 'all', '--profile', 'release', '--tier', 'full',
                         '--sanitizer', 'address', '--variant', variant, '--jobs', '2'],
                        system=system, machine=machine,
                    )
                    self.assertEqual(resolved_native, native)
                    self.assertEqual(resolved_triple, triple)
                    self.assertEqual(selected, root_variants.features(variant))
                    self.assertEqual(engines, root_variants.engines(variant))
                    plan = dict((phase, commands) for phase, _, commands in pipeline.plan_commands(
                        args, selected, engines, resolved_native, resolved_triple))
                    self.assertEqual(list(plan), ['references', 'consumers', 'validate'])
                    self.assertIn(['python3', 'tools/prepare_optional_deps.py', '--jobs', 2, *expected_engines],
                                  plan['references'])
                    self.assertIn(['python3', 'tools/aom_sanitizer.py', '--root-reference'], plan['references'])
                    baseline = f'build/root-c-{native}-release-{variant}'
                    candidate = f'build/root-rust-production-{native}-release-{variant}'
                    refs = f'build/root-references-{triple}-release'
                    self.assertIn(['python3', 'tools/build.py', 'baseline', '--asan', '--instrumented-aom-reference',
                                   '--jobs', 2, *expected_features, '--root-references', refs,
                                   '--build-dir', baseline + '-asan'], plan['references'])
                    self.assertEqual(plan['consumers'], [[
                        'python3', 'tools/build.py', 'port', '--jobs', 2, *expected_features, '--asan',
                        '--root-references', refs, '--owned-production',
                        '--build-dir', candidate + '-asan',
                    ]])
                    self.assertEqual(plan['validate'], [[
                        'python3', 'tools/validate_root_profile.py', '--baseline', baseline + '-asan',
                        '--port', candidate + '-asan', '--reference-baseline', baseline, '--sanitizer', 'address',
                        '--profile', 'release', '--variant', variant, '--tier', 'full', '--jobs', 2,
                    ]])

    def test_pipeline_rejects_sanitized_avm_and_production_optional_engines(self):
        for variant, extra, fragment in [
            ('avm', [], 'Unknown or noncanonical'),
            ('libgav1-avm', [], 'Unknown or noncanonical'),
            ('libgav1-rav1e-svt-libyuv', ['--profile', 'debug'], 'complete original suite'),
            ('libgav1-rav1e-svt-libyuv', ['--tier', 'smoke'], 'complete original suite'),
        ]:
            with self.subTest(variant=variant, extra=extra):
                result = subprocess.run([sys.executable, str(REPOSITORY / 'tools/root_pipeline.py'), '--phase', 'validate',
                                         '--sanitizer', 'address', '--profile', 'release', '--tier', 'full',
                                         '--variant', variant, *extra],
                                        cwd=REPOSITORY, capture_output=True, text=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(fragment, result.stderr)


class SanitizerReferenceGuards(unittest.TestCase):
    def database(self, build, extra=(), drop=None, units=28):
        build.mkdir(parents=True, exist_ok=True)
        entries = []
        for index in range(units):
            source = f'/original/src/unit{index}.c'
            flags = ['-I' + str(build / 'include'), '-ffp-contract=off', *extra, '-O3', '-DNDEBUG']
            if drop and index == 0:
                flags.remove(drop)
            entries.append(dict(directory=str(build), file=source, command=shlex.join(
                ['/usr/bin/clang-16', *flags, '-o', f'CMakeFiles/avif_obj.dir/src/unit{index}.c.o', '-c', source])))
        entries.append(dict(directory=str(build), file='/original/tests/consumer.cc',
                            command='/usr/bin/clang++-16 -o consumer.o -c /original/tests/consumer.cc'))
        (build / 'compile_commands.json').write_text(json.dumps(entries))
        return build

    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.root = Path(self.directory.name)
        self.reference = validator.library_commands(self.database(self.root / 'root-c-linux-release-default'))

    def tearDown(self):
        self.directory.cleanup()

    def test_appended_instrumentation_matches_original_preprocessing(self):
        build = self.database(self.root / 'root-c-linux-release-default-asan',
                              ['-fsanitize=address', '-fno-omit-frame-pointer'])
        self.assertEqual(validator.library_commands(build, 'address'), self.reference)

    def test_uninstrumented_unit_is_rejected(self):
        build = self.database(self.root / 'root-c-linux-release-default-asan',
                              ['-fsanitize=address', '-fno-omit-frame-pointer'], drop='-fsanitize=address')
        with self.assertRaises(SystemExit):
            validator.library_commands(build, 'address')

    def test_changed_preprocessing_is_detected(self):
        build = self.database(self.root / 'root-c-linux-release-default-asan',
                              ['-fsanitize=address', '-fno-omit-frame-pointer', '-DCHANGED'])
        self.assertNotEqual(validator.library_commands(build, 'address'), self.reference)

    def test_incomplete_library_closure_is_rejected(self):
        build = self.database(self.root / 'root-c-linux-release-default-asan',
                              ['-fsanitize=address', '-fno-omit-frame-pointer'], units=27)
        with self.assertRaises(SystemExit):
            validator.library_commands(build, 'address')

    def test_optional_engine_26_unit_closure_matches_sanitized_preprocessing(self):
        units = len(root_variants.sources('libgav1-rav1e-svt-libyuv'))
        self.assertEqual(units, 26)
        reference = validator.library_commands(
            self.database(self.root / 'root-c-linux-release-libgav1-rav1e-svt-libyuv', units=units),
            units=units,
        )
        sanitized = self.database(
            self.root / 'root-c-linux-release-libgav1-rav1e-svt-libyuv-asan',
            ['-fsanitize=address', '-fno-omit-frame-pointer'],
            units=units,
        )
        self.assertEqual(validator.library_commands(sanitized, 'address', units=units), reference)
        incomplete = self.database(
            self.root / 'root-c-linux-release-libgav1-rav1e-svt-libyuv-asan-short',
            ['-fsanitize=address', '-fno-omit-frame-pointer'],
            units=units - 1,
        )
        with self.assertRaises(SystemExit):
            validator.library_commands(incomplete, 'address', units=units)

    def test_configuration_requires_exact_options_and_pinned_engines(self):
        deps = self.root / 'build/deps'
        rav1e = deps / 'rav1e-install/lib/librav1e.so'
        svt = deps / 'svt-av1-install/lib/libSvtAv1Enc.so'
        rav1e.parent.mkdir(parents=True)
        svt.parent.mkdir(parents=True)
        rav1e.touch()
        svt.touch()
        imported = [deps / archive for archive, _ in root_variants.IMPORTED_ENGINES.values()]
        for archive in imported:
            archive.parent.mkdir(parents=True)
            archive.touch()

        def check(cache, variant):
            settings = validator.parse_cmake_cache(cache)
            return validator.check_configuration(settings, variant, 'consumer', self.root)

        container_off = (
            'AVIF_ENABLE_EXPERIMENTAL_MINI:BOOL=OFF\n'
            'AVIF_ENABLE_EXPERIMENTAL_EXTENDED_PIXI:BOOL=OFF\n'
            + ''.join(f'{option}:STRING={value}\n' for option, value in root_variants.REQUIRED_OPTIONS.items())
            + f'LIBAVIF_RS_NATIVE_DEPENDENCY_ROOT:UNINITIALIZED={self.root}\n'
        )
        valid = container_off + (
            'AVIF_CODEC_LIBGAV1:STRING=SYSTEM\n'
            'AVIF_CODEC_RAV1E:STRING=SYSTEM\n'
            'AVIF_CODEC_SVT:STRING=SYSTEM\n'
            'AVIF_LIBYUV:STRING=SYSTEM\n'
            f'RAV1E_LIBRARY:FILEPATH={rav1e}\n'
            f'SVT_LIBRARY:FILEPATH={svt}\n'
        )
        self.assertEqual(
            check(valid, 'libgav1-rav1e-svt-libyuv'),
            ['libgav1', 'rav1e', 'svt', 'libyuv'],
        )
        # System rav1e outside build/deps is rejected.
        system_rav1e = self.root / 'usr/lib/librav1e.so'
        system_rav1e.parent.mkdir(parents=True)
        system_rav1e.touch()
        with self.assertRaisesRegex(SystemExit, 'pinned task-local rav1e'):
            check(valid.replace(str(rav1e), str(system_rav1e)), 'libgav1-rav1e-svt-libyuv')
        # A libgav1 or libyuv that CMake found on the host is rejected.
        for setting in ['LIBGAV1_LIBRARY:FILEPATH=/usr/lib/libgav1.a', 'LIBYUV_LIBRARY:FILEPATH=/usr/lib/libyuv.a']:
            with self.assertRaisesRegex(SystemExit, 'pinned task-local lib'):
                check(valid + setting + '\n', 'libgav1-rav1e-svt-libyuv')
        with self.assertRaisesRegex(SystemExit, 'pinned task-local libgav1'):
            check(valid.replace(f'ROOT:UNINITIALIZED={self.root}', 'ROOT:UNINITIALIZED=/other'), 'libgav1-rav1e-svt-libyuv')
        for archive in imported:
            archive.unlink()
            with self.assertRaisesRegex(SystemExit, f'pinned task-local {archive.stem}'):
                check(valid, 'libgav1-rav1e-svt-libyuv')
            archive.touch()
        # Disabled engine when requested is rejected.
        with self.assertRaisesRegex(SystemExit, 'AVIF_CODEC_SVT'):
            check(valid.replace('AVIF_CODEC_SVT:STRING=SYSTEM', 'AVIF_CODEC_SVT:STRING=OFF'),
                  'libgav1-rav1e-svt-libyuv')
        # Container-only variant requires all optional engines OFF.
        container = container_off + (
            'AVIF_CODEC_LIBGAV1:STRING=OFF\n'
            'AVIF_CODEC_RAV1E:STRING=OFF\n'
            'AVIF_CODEC_SVT:STRING=OFF\n'
            'AVIF_LIBYUV:STRING=OFF\n'
        )
        self.assertEqual(check(container, 'default'), [])
        with self.assertRaisesRegex(SystemExit, 'AVIF_CODEC_LIBGAV1'):
            check(container.replace('AVIF_CODEC_LIBGAV1:STRING=OFF', 'AVIF_CODEC_LIBGAV1:STRING=SYSTEM'), 'default')
        # Container options must be exactly those of the variant, and AVM is separate.
        mini = container.replace('EXPERIMENTAL_MINI:BOOL=OFF', 'EXPERIMENTAL_MINI:BOOL=ON')
        self.assertEqual(check(mini, 'mini'), [])
        for cache, variant, setting in [
            (container, 'mini', 'EXPERIMENTAL_MINI'),
            (mini, 'default', 'EXPERIMENTAL_MINI'),
            (container, 'extended-pixi', 'EXPERIMENTAL_EXTENDED_PIXI'),
            (container.replace('AVM:STRING=OFF', 'AVM:STRING=SYSTEM'), 'default', 'AVM'),
            *((container.replace(f'{option}:STRING={value}\n', f'{option}:STRING=OTHER\n'), 'default', option)
              for option, value in root_variants.REQUIRED_OPTIONS.items()),
        ]:
            with self.assertRaisesRegex(SystemExit, setting):
                check(cache, variant)

    def listing(self, *members):
        return ''.join(f'/x/libavif.a:{name}:{line}\n' for name, line in members)

    def test_every_selected_member_must_reference_the_runtime(self):
        complete = self.listing(('avif.avif.1-cgu.0.rcgu.o', '                 U ___asan_init'),
                                ('avif.avif.1-cgu.1.rcgu.o', '                 U __asan_init'),
                                ('3a-absvdi2.o', '0000000000000000 T ___absvdi2'))
        partial = complete + self.listing(('aom.aom.2-cgu.0.rcgu.o', '0000000000000000 T aom_codec_version'))
        with patch.object(validator, 'symbols', return_value=complete):
            self.assertTrue(validator.instrumented(Path('/x/libavif.a'), ('avif.avif.', 'aom.aom.')))
            self.assertFalse(validator.instrumented(Path('/x/libavif.a')))
        with patch.object(validator, 'symbols', return_value=partial):
            self.assertFalse(validator.instrumented(Path('/x/libavif.a'), ('avif.avif.', 'aom.aom.')))
        with patch.object(validator, 'symbols', return_value=self.listing(('x.o', '                 U malloc'))):
            self.assertFalse(validator.instrumented(Path('/x/libavif.a'), ('avif.avif.',)))

    def test_consumer_requires_a_defined_runtime(self):
        exe = self.root / 'root-c-linux-release-libgav1-rav1e-svt-libyuv-asan/avifenc'
        exe.parent.mkdir(parents=True)
        exe.touch()
        runtime = self.root / 'sysroot/lib/rustlib/x86_64-unknown-linux-gnu/lib/librustc-nightly_rt.asan.a'
        runtime.parent.mkdir(parents=True)
        runtime.touch()
        clean_graph = {
            str(exe.resolve()): ['librav1e.so', 'libSvtAv1Enc.so', 'libc.so.6'],
            str((self.root / 'deps/librav1e.so').resolve()): ['libc.so.6'],
            str((self.root / 'deps/libSvtAv1Enc.so').resolve()): ['libc.so.6'],
            '/lib/x86_64-linux-gnu/libc.so.6': [],
        }
        with patch.object(validator, 'symbols', return_value='0000000000401000 T __asan_init\n'), \
             patch.object(validator, 'elf_dynamic_graph', return_value=clean_graph):
            self.assertTrue(validator.runtime_linked(exe))
            self.assertTrue(validator.runtime_linked(exe, runtime))
        with patch.object(validator, 'symbols', return_value='                 U __asan_init\n'), \
             patch.object(validator, 'elf_dynamic_graph', return_value=clean_graph):
            self.assertFalse(validator.runtime_linked(exe))
            self.assertFalse(validator.runtime_linked(exe, runtime))

    def test_elf_static_consumer_rejects_conflicting_dynamic_or_wrong_map_runtime(self):
        exe = self.root / 'root-rust-linux-release-libgav1-rav1e-svt-libyuv-asan/avifenc'
        exe.parent.mkdir(parents=True)
        exe.touch()
        runtime = self.root / 'sysroot/lib/librustc-nightly_rt.asan.a'
        other_static = self.root / 'clang/lib/libclang_rt.asan-x86_64.a'
        other_extra = self.root / 'clang/lib/libclang_rt.asan_static-x86_64.a'
        for path in [runtime, other_static, other_extra]:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.touch()
        clean_graph = {
            str(exe.resolve()): ['librav1e.so', 'libSvtAv1Enc.so', 'libc.so.6'],
            str((self.root / 'deps/librav1e.so').resolve()): ['libc.so.6'],
            str((self.root / 'deps/libSvtAv1Enc.so').resolve()): ['libc.so.6'],
        }
        transitive_asan_graph = dict(clean_graph)
        transitive_asan_graph[str((self.root / 'deps/librav1e.so').resolve())] = ['libasan.so.8', 'libc.so.6']
        transitive_asan_graph['/lib/x86_64-linux-gnu/libasan.so.8'] = ['libc.so.6']
        link_map = Path(str(exe) + '.map')
        valid_map = (
            f'LOAD {runtime.resolve()}\n'
            f'LOAD {exe.parent / "CMakeFiles/avifenc.dir/apps/avifenc.c.o"}\n'
            'Cross Reference Table\n\n'
            'Symbol                                            File\n'
            f'__asan_init                                       {runtime.resolve()}(asan_rtl.cpp.o)\n'
            f'                                                  {exe.parent / "avifenc.c.o"}\n'
        )
        link_map.write_text(valid_map)
        defined = '0000000000401000 T __asan_init\n'
        with patch.object(validator, 'symbols', return_value=defined):
            # Matching static runtime archive + clean dynamic graph passes.
            with patch.object(validator, 'elf_dynamic_graph', return_value=clean_graph):
                self.assertTrue(validator.runtime_linked(exe, runtime))
            # Transitive dynamic ASan runtime mixed in via optional shared engine is rejected.
            with patch.object(validator, 'elf_dynamic_graph', return_value=transitive_asan_graph):
                self.assertFalse(validator.runtime_linked(exe, runtime))
            # Wrong static ASan runtime defining __asan_init in link map is rejected.
            link_map.write_text(valid_map.replace(str(runtime.resolve()), str(other_static.resolve())))
            with patch.object(validator, 'elf_dynamic_graph', return_value=clean_graph):
                self.assertFalse(validator.runtime_linked(exe, runtime))
            # Mixing a second static ASan archive into the link map is rejected.
            link_map.write_text(f'LOAD {other_extra.resolve()}\n' + valid_map)
            with patch.object(validator, 'elf_dynamic_graph', return_value=clean_graph):
                self.assertFalse(validator.runtime_linked(exe, runtime))

    def test_elf_static_consumer_parses_demangled_gnu_cref_symbols(self):
        exe = self.root / 'root-rust-linux-release-default-asan/avifenc'
        exe.parent.mkdir(parents=True)
        exe.touch()
        runtime = self.root / 'sysroot/lib/rustlib/x86_64-unknown-linux-gnu/lib/librustc-nightly_rt.asan.a'
        libavif = self.root / 'target/x86_64-unknown-linux-gnu/release/libavif.a'
        other_static = self.root / 'llvm-16/lib/clang/16/lib/linux/libclang_rt.asan_static-x86_64.a'
        for path in [runtime, libavif, other_static]:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.touch()
        rt = runtime.resolve()
        avif = libavif.resolve()
        other = other_static.resolve()
        clean_graph = {
            str(exe.resolve()): ['libm.so.6', 'libc.so.6', 'ld-linux-x86-64.so.2'],
            '/lib/x86_64-linux-gnu/libm.so.6': ['libc.so.6'],
            '/lib/x86_64-linux-gnu/libc.so.6': ['ld-linux-x86-64.so.2'],
            '/lib64/ld-linux-x86-64.so.2': [],
        }
        # Reproduces Ubuntu 24.04 GNU ld --cref output for LLVM 16 + rustc
        # nightly static ASan, including demangled C++ and Rust symbols with
        # spaces and parentheses.
        demangled_map = (
            'Archive member included to satisfy reference by file (symbol)\n\n'
            f'{rt}(asan_preinit.cpp.o)\n'
            '                              (--whole-archive)\n'
            f'LOAD {rt}\n'
            'LOAD CMakeFiles/avifenc.dir/apps/avifenc.c.o\n'
            f'LOAD {avif}\n'
            'LOAD /lib/x86_64-linux-gnu/libc.so.6\n'
            'Cross Reference Table\n\n'
            'Symbol                                            File\n'
            f'<&[u8; 4] as core::slice::cmp::SliceContains>::slice_contains {avif}(avif.avif.d4c585e58ced2988-cgu.08.rcgu.o)\n'
            f'TLS wrapper function for __sancov_lowest_stack    {rt}(sanitizer_coverage_libcdep_new.cpp.o)\n'
            f'__asan::AsanThread::StartSwitchFiber(void**, void const*, unsigned long) {rt}(asan_thread.cpp.o)\n'
            f'__asan_init                                       {rt}(asan_rtl.cpp.o)\n'
            f'                                                  {avif}(aom.aom.d545c58769effefa-cgu.05.rcgu.o)\n'
            f'__sanitizer::internal_memcpy(void*, void const*, unsigned long) {rt}(sanitizer_libc.cpp.o)\n'
        )
        link_map = Path(str(exe) + '.map')
        link_map.write_text(demangled_map)
        owners, objects = validator.gnu_link_map_owners(link_map)
        self.assertEqual(owners['__asan_init'], f'{rt}(asan_rtl.cpp.o)')
        self.assertEqual(
            owners['TLS wrapper function for __sancov_lowest_stack'],
            f'{rt}(sanitizer_coverage_libcdep_new.cpp.o)',
        )
        self.assertEqual(
            owners['__asan::AsanThread::StartSwitchFiber(void**, void const*, unsigned long)'],
            f'{rt}(asan_thread.cpp.o)',
        )
        self.assertIn(f'{avif}(aom.aom.d545c58769effefa-cgu.05.rcgu.o)', objects)
        nm_output = f'{exe}:0000000000401000 T __asan_init\n'
        with patch.object(validator, 'symbols', return_value=nm_output), \
             patch.object(validator, 'elf_dynamic_graph', return_value=clean_graph):
            self.assertTrue(validator.runtime_linked(exe, runtime))
            # A conflicting ASan archive defining a demangled C++ symbol is still rejected.
            link_map.write_text(
                demangled_map
                + f'__asan::ConflictingHelper(void*, void*)           {other}(asan_static.cpp.o)\n'
            )
            self.assertFalse(validator.runtime_linked(exe, runtime))
            # A conflicting ASan archive appearing only as an indented reference is rejected.
            link_map.write_text(
                demangled_map
                + f'                                                  {other}(asan_static.cpp.o)\n'
            )
            self.assertFalse(validator.runtime_linked(exe, runtime))

    def test_elf_dynamic_consumer_requires_exact_selected_asan_so(self):
        runtime_dir = self.root / 'nightly/lib'
        other_dir = self.root / 'other/lib'
        runtime_dir.mkdir(parents=True)
        other_dir.mkdir(parents=True)
        runtime = runtime_dir / 'librustc-nightly_rt.asan.so'
        other = other_dir / 'libasan.so.8'
        runtime.touch()
        other.touch()
        exe = self.root / 'root-rust-linux-release-libgav1-rav1e-svt-libyuv-asan/avifenc'
        exe.parent.mkdir(parents=True)
        exe.touch()
        imported = '                 U __asan_init\n'
        exact_graph = {
            str(exe.resolve()): ['librustc-nightly_rt.asan.so', 'librav1e.so', 'libc.so.6'],
            str(runtime.resolve()): ['libc.so.6'],
            str((self.root / 'deps/librav1e.so').resolve()): ['libc.so.6'],
        }
        mixed_graph = dict(exact_graph)
        mixed_graph[str((self.root / 'deps/librav1e.so').resolve())] = ['libasan.so.8', 'libc.so.6']
        mixed_graph[str(other.resolve())] = ['libc.so.6']
        wrong_graph = {
            str(exe.resolve()): ['libasan.so.8', 'libc.so.6'],
            str(other.resolve()): ['libc.so.6'],
        }
        indirect_only_graph = {
            str(exe.resolve()): ['librav1e.so', 'libc.so.6'],
            str((self.root / 'deps/librav1e.so').resolve()): ['librustc-nightly_rt.asan.so'],
            str(runtime.resolve()): ['libc.so.6'],
        }
        with patch.object(validator, 'symbols', return_value=imported):
            with patch.object(validator, 'elf_dynamic_graph', return_value=exact_graph):
                self.assertTrue(validator.runtime_linked(exe, runtime))
            with patch.object(validator, 'elf_dynamic_graph', return_value=mixed_graph):
                self.assertFalse(validator.runtime_linked(exe, runtime))
            with patch.object(validator, 'elf_dynamic_graph', return_value=wrong_graph):
                self.assertFalse(validator.runtime_linked(exe, runtime))
            with patch.object(validator, 'elf_dynamic_graph', return_value=indirect_only_graph):
                self.assertFalse(validator.runtime_linked(exe, runtime))
        # Defined T __asan_init when expecting a dynamic .so runtime is rejected.
        with patch.object(validator, 'symbols', return_value='0000000000401000 T __asan_init\n'), \
             patch.object(validator, 'elf_dynamic_graph', return_value=exact_graph):
            self.assertFalse(validator.runtime_linked(exe, runtime))

    def test_macho_consumer_requires_exact_selected_asan_dylib(self):
        runtime_dir = self.root / 'nightly/lib'
        other_dir = self.root / 'other/lib'
        runtime_dir.mkdir(parents=True)
        other_dir.mkdir(parents=True)
        runtime = runtime_dir / 'librustc-nightly_rt.asan.dylib'
        other = other_dir / 'libclang_rt.asan_osx_dynamic.dylib'
        runtime.touch()
        other.touch()
        exe = self.root / 'avifenc'
        exe.touch()

        imported = '                 U ___asan_init\n'
        with patch.object(validator, 'symbols', return_value=imported):
            # Exact @rpath resolution to the selected nightly's dylib passes.
            with patch.object(validator, 'dynamic_info',
                              return_value=((str(runtime_dir),), ('@rpath/librustc-nightly_rt.asan.dylib', '/usr/lib/libSystem.B.dylib'))):
                self.assertTrue(validator.runtime_linked(exe, runtime))
            # Mixing in a second ASan runtime (e.g. AppleClang) is rejected.
            with patch.object(validator, 'dynamic_info',
                              return_value=((str(runtime_dir),), ('@rpath/librustc-nightly_rt.asan.dylib', str(other)))):
                self.assertFalse(validator.runtime_linked(exe, runtime))
            # Pointing to another directory's dylib or missing rpath is rejected.
            with patch.object(validator, 'dynamic_info',
                              return_value=((str(other_dir),), ('@rpath/librustc-nightly_rt.asan.dylib',))):
                self.assertFalse(validator.runtime_linked(exe, runtime))
            # Missing ASan dylib load command is rejected.
            with patch.object(validator, 'dynamic_info',
                              return_value=((str(runtime_dir),), ('/usr/lib/libSystem.B.dylib',))):
                self.assertFalse(validator.runtime_linked(exe, runtime))
        # Missing ___asan_init symbol reference is rejected even with matching dylib.
        with patch.object(validator, 'symbols', return_value='                 U _malloc\n'), \
             patch.object(validator, 'dynamic_info',
                          return_value=((str(runtime_dir),), ('@rpath/librustc-nightly_rt.asan.dylib',))):
            self.assertFalse(validator.runtime_linked(exe, runtime))

    def test_pipeline_rejects_sanitized_debug_or_bounded_tiers(self):
        for arguments in [['--profile', 'debug', '--tier', 'full'], ['--profile', 'release', '--tier', 'smoke']]:
            result = subprocess.run([sys.executable, str(REPOSITORY / 'tools/root_pipeline.py'), '--phase', 'validate',
                                     '--sanitizer', 'address', *arguments],
                                    cwd=REPOSITORY, capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('complete original suite', result.stderr)


class DebugReferenceGuards(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        patcher = patch.object(validator, 'REFERENCES', self.root / 'references')
        patcher.start()
        self.addCleanup(patcher.stop)

    def make_references(self, profile):
        """The dav1d, SharpYUV and AOM settings of a build with recorded original archives."""
        directory = self.root / f'references/root-references-{root_production.native_target()}-{profile}'
        archives = {'dav1d': directory / 'dav1d/src/libdav1d.a', 'sharpyuv': directory / 'sharpyuv/libsharpyuv.a'}
        for name, path in archives.items():
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(f'{name} {profile}')
        (directory / 'reference-profile.json').write_text(json.dumps(dict(
            target=root_production.native_target(), profile=profile, original_dav1d_units=51, original_sharpyuv_units=7,
            references={name: dict(path=str(path), sha256=root_production.digest(path)) for name, path in archives.items()},
            source_manifests_sha256={})))
        return (f'DAV1D_LIBRARY:FILEPATH={archives["dav1d"]}\n'
                f'LIBSHARPYUV_LIBRARY:FILEPATH={archives["sharpyuv"]}\n'
                f'LIBAVIF_RS_AOM_REFERENCE_BUILD:UNINITIALIZED={self.root}/references/aom-native-{profile}\n'
                'LIBAVIF_RS_AOM_IN_RUST:UNINITIALIZED=ON\n')

    def make_build(self, name, profile='debug', units=28, c_flags='-ffp-contract=off',
                   extra_unit_flags=(), drop_flag=None, build_type=None, include_ref_profile=False):
        build = self.root / name
        build.mkdir(parents=True, exist_ok=True)
        resolved_build_type = build_type if build_type is not None else ('Debug' if profile == 'debug' else 'Release')
        profile_flags = ['-g'] if profile == 'debug' else ['-O3', '-DNDEBUG']
        (build / 'CMakeCache.txt').write_text(
            f'CMAKE_BUILD_TYPE:STRING={resolved_build_type}\n'
            f'CMAKE_C_COMPILER:FILEPATH=/usr/bin/clang\n'
            f'CMAKE_C_FLAGS:STRING={c_flags}\n'
            f'CMAKE_C_FLAGS_DEBUG:STRING=-g\n'
            f'CMAKE_C_FLAGS_RELEASE:STRING=-O3 -DNDEBUG\n'
            + ''.join(f'{option}:BOOL=OFF\n' for option in [
                *root_variants.CONTAINER_OPTIONS.values(), *root_variants.CMAKE_OPTIONS.values()])
            + self.make_references(profile)
            + ''.join(f'{option}:STRING={value}\n' for option, value in root_variants.REQUIRED_OPTIONS.items())
        )
        sources = [str(REPOSITORY / source) for source in root_variants.sources('default')]
        entries = []
        for index, source in enumerate(sources[:units]):
            flags = ['-I' + str(build / 'include'), *shlex.split(c_flags), *profile_flags, *extra_unit_flags]
            if drop_flag and index == 0 and drop_flag in flags:
                flags.remove(drop_flag)
            entries.append(dict(
                directory=str(build),
                file=source,
                command=shlex.join(['/usr/bin/clang', *flags, '-o', f'CMakeFiles/avif_obj.dir/src/unit{index}.c.o', '-c', source]),
            ))
        (build / 'compile_commands.json').write_text(json.dumps(entries))
        if include_ref_profile:
            record = root_build.verify_baseline_reference(build, profile)
            (build / 'reference-profile.json').write_text(json.dumps(record, indent=2) + '\n')
        return build

    def test_baseline_reference_verification_accepts_noncontracting_debug_reference(self):
        baseline = self.make_build('baseline-debug', profile='debug', include_ref_profile=True)
        record = root_build.verify_baseline_reference(baseline, 'debug')
        self.assertEqual(record['profile'], 'debug')
        self.assertEqual(record['cmake_build_type'], 'Debug')
        self.assertTrue(record['noncontracting_fp'])
        self.assertFalse(record['ndebug_defined'])
        self.assertTrue(record['assertions_enabled'])
        self.assertTrue(record['debug_symbols'])
        self.assertEqual(record['original_translation_units'], 28)

    def test_baseline_reference_verification_rejects_mismatched_or_incomplete_debug_flags(self):
        # Release CMake build type rejected for Debug.
        release_type = self.make_build('baseline-wrong-type', profile='debug', build_type='Release')
        with self.assertRaisesRegex(SystemExit, 'CMAKE_BUILD_TYPE'):
            root_build.verify_baseline_reference(release_type, 'debug')
        # -DNDEBUG in a Debug unit is rejected.
        with_ndebug = self.make_build('baseline-ndebug', profile='debug', extra_unit_flags=['-DNDEBUG'])
        with self.assertRaisesRegex(SystemExit, 'NDEBUG mismatch'):
            root_build.verify_baseline_reference(with_ndebug, 'debug')
        # Missing -g debug symbols in a Debug unit is rejected.
        no_symbols = self.make_build('baseline-no-g', profile='debug', drop_flag='-g')
        with self.assertRaisesRegex(SystemExit, 'debug symbols'):
            root_build.verify_baseline_reference(no_symbols, 'debug')
        # -g0 disables debug symbols and is rejected for Debug.
        g0_only = self.make_build('baseline-g0', profile='debug', drop_flag='-g', extra_unit_flags=['-g0'])
        with self.assertRaisesRegex(SystemExit, 'debug symbols'):
            root_build.verify_baseline_reference(g0_only, 'debug')
        # Missing ADR 0024 -ffp-contract=off is rejected.
        contracting = self.make_build('baseline-contract', profile='debug', c_flags='')
        with self.assertRaisesRegex(SystemExit, '-ffp-contract=off'):
            root_build.verify_baseline_reference(contracting, 'debug')

    def test_build_cli_debug_implies_matching_c_debug_references_without_upstream_debug_flag(self):
        target = 'aarch64-apple-darwin' if platform.system() == 'Darwin' else 'x86_64-unknown-linux-gnu'
        (self.root / 'reference-profile.json').write_text(json.dumps(dict(
            target=target, profile='release', original_dav1d_units=51, original_sharpyuv_units=7)))
        for implementation in ['baseline', 'port']:
            with self.subTest(implementation=implementation):
                cmd = [sys.executable, str(REPOSITORY / 'tools/build.py'), implementation,
                       '--debug', '--root-references', str(self.root)]
                result = subprocess.run(cmd, cwd=REPOSITORY, capture_output=True, text=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn('different target, C profile, or source closure', result.stdout + result.stderr)

    def test_validate_c_reference_accepts_matching_debug_and_release_and_records_provenance(self):
        for profile, expected_build_type, expected_ndebug in [('debug', 'Debug', False), ('release', 'Release', True)]:
            with self.subTest(profile=profile):
                baseline = self.make_build(f'c-{profile}', profile=profile, include_ref_profile=True)
                port = self.make_build(f'rust-{profile}', profile=profile)
                record = dict(preprocessing_profile=profile, variant='default', original_translation_units=28)
                provenance = validator.verify_c_reference(baseline, port, record)
                self.assertEqual(provenance['preprocessing_profile'], profile)
                self.assertEqual(provenance['cmake_build_type'], expected_build_type)
                self.assertEqual(provenance['port_cmake_build_type'], expected_build_type)
                self.assertTrue(provenance['noncontracting_fp'])
                self.assertEqual(provenance['ndebug_defined'], expected_ndebug)
                self.assertEqual(provenance['assertions_enabled'], not expected_ndebug)
                self.assertEqual(provenance['debug_symbols'], profile == 'debug')
                self.assertEqual(provenance['original_translation_units'], 28)
                self.assertEqual(provenance['compile_commands_sha256'], root_production.digest(baseline / 'compile_commands.json'))
                self.assertEqual(provenance['cmake_cache_sha256'], root_production.digest(baseline / 'CMakeCache.txt'))
                self.assertEqual(provenance['port_cmake_cache_sha256'], root_production.digest(port / 'CMakeCache.txt'))

    def test_validate_c_reference_rejects_release_vs_debug_mismatches(self):
        debug_baseline = self.make_build('c-debug-ok', profile='debug', include_ref_profile=True)
        debug_port = self.make_build('rust-debug-ok', profile='debug')
        release_baseline = self.make_build('c-release-ok', profile='release', include_ref_profile=True)
        release_port = self.make_build('rust-release-ok', profile='release')
        debug_record = dict(preprocessing_profile='debug', variant='default', original_translation_units=28)
        release_record = dict(preprocessing_profile='release', variant='default', original_translation_units=28)

        # Debug profile paired with Release C baseline is rejected.
        with self.assertRaisesRegex(SystemExit, 'CMAKE_BUILD_TYPE'):
            validator.verify_c_reference(release_baseline, debug_port, debug_record)
        # Debug profile paired with Release Rust consumer CMake build is rejected.
        with self.assertRaisesRegex(SystemExit, 'Rust consumer CMAKE_BUILD_TYPE'):
            validator.verify_c_reference(debug_baseline, release_port, debug_record)
        # Release profile paired with Debug C baseline is rejected.
        with self.assertRaisesRegex(SystemExit, 'CMAKE_BUILD_TYPE'):
            validator.verify_c_reference(debug_baseline, release_port, release_record)
        # Debug baseline with Release-preprocessed -DNDEBUG unit is rejected.
        mixed_ndebug = self.make_build('c-debug-ndebug', profile='debug', extra_unit_flags=['-DNDEBUG'])
        with self.assertRaisesRegex(SystemExit, 'NDEBUG mismatch'):
            validator.verify_c_reference(mixed_ndebug, debug_port, debug_record)
        # Debug baseline without debug symbols (-g) is rejected.
        no_g = self.make_build('c-debug-no-g', profile='debug', drop_flag='-g')
        with self.assertRaisesRegex(SystemExit, 'debug symbols'):
            validator.verify_c_reference(no_g, debug_port, debug_record)
        # Rust consumer without ADR 0024 -ffp-contract=off is rejected.
        contracting_port = self.make_build('rust-debug-contract', profile='debug', c_flags='')
        with self.assertRaisesRegex(SystemExit, '-ffp-contract=off'):
            validator.verify_c_reference(debug_baseline, contracting_port, debug_record)
        # Tampered reference-profile.json disagreeing on profile is rejected.
        bad_ref = self.make_build('c-debug-bad-ref', profile='debug', include_ref_profile=True)
        tampered = json.loads((bad_ref / 'reference-profile.json').read_text())
        tampered['profile'] = 'release'
        (bad_ref / 'reference-profile.json').write_text(json.dumps(tampered))
        with self.assertRaisesRegex(SystemExit, 'reference-profile.json'):
            validator.verify_c_reference(bad_ref, debug_port, debug_record)

    def test_validate_c_reference_rejects_another_configuration(self):
        record = dict(preprocessing_profile='release', variant='default', original_translation_units=28)
        baseline = self.make_build('c-release', profile='release')
        port = self.make_build('rust-release', profile='release')
        validator.verify_c_reference(baseline, port, record)
        # The default reference does not stand in for another container configuration.
        with self.assertRaisesRegex(SystemExit, 'original C reference container configuration'):
            validator.verify_c_reference(baseline, port, dict(record, variant='extended-pixi'))
        # A host engine is rejected without a sanitizer, too.
        cache = baseline / 'CMakeCache.txt'
        original = cache.read_text()
        cache.write_text(original.replace('AVIF_CODEC_RAV1E:BOOL=OFF', 'AVIF_CODEC_RAV1E:STRING=SYSTEM')
                         + 'RAV1E_LIBRARY:FILEPATH=/usr/lib/librav1e.so\n')
        engine_units = len(root_variants.sources('rav1e'))
        with self.assertRaisesRegex(SystemExit, 'pinned task-local rav1e'):
            validator.verify_c_reference(baseline, port, dict(record, variant='rav1e',
                                                              original_translation_units=engine_units))
        cache.write_text(original)
        # Host libraries in place of the pinned original archives are rejected in both builds.
        for build in [baseline, port]:
            cache = build / 'CMakeCache.txt'
            original = cache.read_text()
            settings = validator.parse_cmake_cache(original)
            for setting in ['DAV1D_LIBRARY', 'LIBSHARPYUV_LIBRARY']:
                for changed in [original.replace(settings[setting], '/opt/homebrew/lib/libhost.dylib'),
                                original.replace(settings[setting], settings[setting].replace('-release', '-debug')),
                                original.replace(f'{setting}:', 'OTHER:')]:
                    cache.write_text(changed)
                    with self.assertRaisesRegex(SystemExit, f'pinned original .* archive: {setting}'):
                        validator.verify_c_reference(baseline, port, record)
            setting = 'LIBAVIF_RS_AOM_REFERENCE_BUILD' if build == baseline else 'LIBAVIF_RS_AOM_IN_RUST'
            cache.write_text(original.replace(f'{setting}:', 'OTHER:'))
            with self.assertRaisesRegex(SystemExit, 'AOM'):
                validator.verify_c_reference(baseline, port, record)
            cache.write_text(original)
        # An archive that differs from its record is rejected.
        archive = Path(validator.parse_cmake_cache(original)['DAV1D_LIBRARY'])
        content = archive.read_text()
        archive.write_text('other')
        with self.assertRaisesRegex(SystemExit, 'identity differs: dav1d'):
            validator.verify_c_reference(baseline, port, record)
        archive.write_text(content)
        # A substituted source with the same unit count is rejected.
        database = baseline / 'compile_commands.json'
        entries = json.loads(database.read_text())
        for replacement in ['/original/src/alpha.c', entries[1]['file']]:
            changed = [dict(entry) for entry in entries]
            changed[0]['file'] = replacement
            database.write_text(json.dumps(changed))
            with self.assertRaises(SystemExit):
                validator.verify_c_reference(baseline, port, record)

    def test_production_proof_rejects_debug_vs_release_mismatch(self):
        proof = dict(
            package='ferrisma-libavif',
            target=root_production.MACOS,
            rust_profile='debug',
            debug_assertions=True,
            variant='default',
            artifacts={},
            compiled_sources={},
        )
        with self.assertRaisesRegex(SystemExit, 'owned production build proof differs'):
            root_production.verify_owned_build(proof, root_production.MACOS, 'release', 'default')

    def test_pipeline_plans_matching_debug_reference_on_macos_and_linux(self):
        for system, machine, native, triple in [
            ('Darwin', 'arm64', 'macos', 'aarch64-apple-darwin'),
            ('Linux', 'x86_64', 'linux', 'x86_64-unknown-linux-gnu'),
        ]:
            with self.subTest(native=native):
                args, selected, engines, resolved_native, resolved_triple = pipeline.parse_args(
                    ['--phase', 'all', '--profile', 'debug', '--tier', 'smoke',
                     '--variant', 'default', '--jobs', '2'],
                    system=system, machine=machine,
                )
                self.assertEqual((resolved_native, resolved_triple), (native, triple))
                plan = dict((phase, commands) for phase, profile, commands in pipeline.plan_commands(
                    args, selected, engines, resolved_native, resolved_triple) if profile == 'debug')
                self.assertEqual(list(plan), ['references', 'consumers', 'validate'])
                refs = f'build/root-references-{triple}-debug'
                baseline = f'build/root-c-{native}-debug-default'
                candidate = f'build/root-rust-production-{native}-debug-default'
                self.assertIn(['python3', 'tools/build_root_references.py', '--jobs', 2, '--debug'], plan['references'])
                self.assertIn(['python3', 'tools/build_aom.py', '--jobs', 2, '--library-only', '--debug'], plan['references'])
                self.assertIn(['python3', 'tools/build.py', 'baseline', '--fetch-deps', '--jobs', 2, '--debug',
                               '--upstream-debug', '--aom-reference-build', 'build/aom-native-debug',
                               '--root-references', refs, '--build-dir', baseline], plan['references'])
                self.assertEqual(plan['consumers'], [[
                    'python3', 'tools/build.py', 'port', '--jobs', 2, '--debug', '--upstream-debug',
                    '--root-references', refs, '--owned-production', '--build-dir', candidate,
                ]])
                self.assertEqual(plan['validate'], [[
                    'python3', 'tools/validate_root_profile.py', '--baseline', baseline, '--port', candidate,
                    '--profile', 'debug', '--variant', 'default', '--tier', 'smoke', '--jobs', 2,
                ]])

    def test_check_abi_rejects_release_c_build_paired_with_debug_profile(self):
        release_baseline = self.make_build('abi-c-release', profile='release')
        result = subprocess.run(
            [sys.executable, str(REPOSITORY / 'tools/check_abi.py'),
             '--build', str(release_baseline), '--production', '--profile', 'debug'],
            cwd=REPOSITORY, capture_output=True, text=True,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('CMAKE_BUILD_TYPE', result.stdout + result.stderr)


if __name__ == '__main__':
    unittest.main()
