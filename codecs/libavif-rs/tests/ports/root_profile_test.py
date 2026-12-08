#!/usr/bin/env python3
"""Reject incomplete, modified, and cross-target generated root evidence."""
import copy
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
import check_root_profile as subject
import build_root_references as reference
import check_aom_root_linkage as linkage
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


class RootProfileGuards(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.previous = subject.ROOT
        subject.ROOT = self.root
        self.addCleanup(setattr, subject, 'ROOT', self.previous)
        units = json.loads((REPOSITORY / 'TRANSLATION.json').read_text())['units']
        (self.root / 'TRANSLATION.json').write_text(json.dumps(dict(units=units)))
        prefix = Path('src/profiles/linux/release/default')
        entries = []
        for index, unit in enumerate(units):
            source = self.root / unit['source']
            source.parent.mkdir(parents=True, exist_ok=True)
            source.write_bytes((REPOSITORY / unit['source']).read_bytes())
            output = prefix / f'subject_{index}.rs'
            path = self.root / output
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(f'pub const SUBJECT_{index}: u32 = {index};\n')
            entries.append(dict(source=unit['source'], source_sha256=subject.digest(source),
                                rust=str(output), rust_sha256=subject.digest(path)))
        selector = prefix / 'modules.rs'
        (self.root / selector).write_text('// Guard fixture; this is not codec execution evidence.\n')
        self.record = dict(generation_target='x86_64-unknown-linux-gnu', preprocessing_profile='release',
                           variant='default', original_translation_units=28, units=entries,
                           selector=str(selector), selector_sha256=subject.digest(self.root / selector))
        self.manifest = self.root / 'profile.json'

    def validate(self, record=None):
        self.manifest.write_text(json.dumps(self.record if record is None else record))
        return subject.validate_profile(self.manifest, 'x86_64-unknown-linux-gnu')

    def test_isolated_crate_links_the_selector_package_includes(self):
        owned = self.root / 'src/read_sample_access.rs'
        owned.write_text('// Owned seam fixture.\n')
        generated = self.root / 'src/profiles/linux/release/default/read.rs'
        generated.write_text('// Generated reader fixture.\n')
        selector = self.root / self.record['selector']
        selector.write_text('pub mod read {\n'
                            '    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/profiles/linux/release/default/read.rs"));\n'
                            '    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/read_sample_access.rs"));\n}\n')
        work = self.root / 'build/work'
        for _ in range(2):  # A rerun replaces its own links.
            subject.link_manifest_includes(selector, work)
        for source in [generated, owned]:
            link = work / source.relative_to(self.root)
            self.assertTrue(link.is_symlink())
            self.assertEqual(link.resolve(), source.resolve())
        # An existing package file outside src/ is not a selector include.
        selector.write_text('include!(concat!(env!("CARGO_MANIFEST_DIR"), "/TRANSLATION.json"));\n')
        with self.assertRaises(SystemExit):
            subject.link_manifest_includes(selector, work)

    def test_complete_matching_profile_is_readable(self):
        self.assertEqual(len(self.validate()['units']), 28)

    def test_missing_original_unit_is_rejected(self):
        self.record['units'].pop()
        with self.assertRaises(SystemExit):
            self.validate()

    def test_duplicate_source_cannot_replace_an_original_unit(self):
        self.record['units'][-1] = copy.deepcopy(self.record['units'][0])
        with self.assertRaises(SystemExit):
            self.validate()

    def test_other_native_target_is_rejected(self):
        self.record['generation_target'] = 'aarch64-apple-darwin'
        with self.assertRaises(SystemExit):
            self.validate()

    def test_unknown_preprocessing_profile_is_rejected(self):
        self.record['preprocessing_profile'] = 'checked'
        with self.assertRaises(SystemExit):
            self.validate()

    def test_changed_original_source_is_rejected(self):
        (self.root / self.record['units'][0]['source']).write_text('changed original source')
        with self.assertRaises(SystemExit):
            self.validate()

    def test_changed_translation_is_rejected(self):
        (self.root / self.record['units'][0]['rust']).write_text('changed translation')
        with self.assertRaises(SystemExit):
            self.validate()

    def test_output_outside_the_declared_profile_is_rejected(self):
        self.record['units'][0]['rust'] = 'src/alpha.rs'
        with self.assertRaises(SystemExit):
            self.validate()

    def test_changed_selector_is_rejected(self):
        (self.root / self.record['selector']).write_text('different module selection')
        with self.assertRaises(SystemExit):
            self.validate()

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

    def test_pipeline_rejects_sanitized_optional_engines(self):
        result = subprocess.run([sys.executable, str(REPOSITORY / 'tools/root_pipeline.py'), '--phase', 'validate',
                                 '--sanitizer', 'address', '--profile', 'release', '--tier', 'full',
                                 '--variant', 'libgav1', '--clang-include', '/nonexistent'],
                                cwd=REPOSITORY, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('without optional engines', result.stderr)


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

    def test_sanitized_profile_never_shares_ordinary_outputs(self):
        record = dict(generation_target='x86_64-unknown-linux-gnu', preprocessing_profile='release', variant='default')
        self.assertNotEqual(subject.profile_work(record, 'address'), subject.profile_work(record))
        ordinary, sanitized = subject.profile_target(record), subject.profile_target(record, 'address')
        self.assertFalse(ordinary.is_relative_to(sanitized) or sanitized.is_relative_to(ordinary))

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
        with patch.object(validator, 'symbols', return_value='0000000000401000 T __asan_init\n'):
            self.assertTrue(validator.runtime_linked(Path('/x/avifenc')))
            self.assertTrue(validator.runtime_linked(Path('/x/avifenc'), Path('/sysroot/librustc-nightly_rt.asan.a')))
        with patch.object(validator, 'symbols', return_value='                 U __asan_init\n'):
            self.assertFalse(validator.runtime_linked(Path('/x/avifenc')))
            self.assertFalse(validator.runtime_linked(Path('/x/avifenc'), Path('/sysroot/librustc-nightly_rt.asan.a')))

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
                                     '--sanitizer', 'address', '--clang-include', '/nonexistent', *arguments],
                                    cwd=REPOSITORY, capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('complete original suite', result.stderr)


if __name__ == '__main__':
    unittest.main()
