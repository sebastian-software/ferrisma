"""Build the complete original and translated archives with one ASan runtime."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

from build_aom import LIBRARY_UNITS, library_entries
from abi_probe import compiler_flags

ROOT = Path(__file__).resolve().parents[1]


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def instrumented_libraries():
    if sys.platform != 'darwin':
        raise SystemExit('The recorded libaom sanitizer runtime mapping targets macOS ARM64')
    subprocess.run(['cargo', 'run', '--locked', '-p', 'ferrisma-xtask', '--', 'provenance', '--codec', 'avif'], cwd=ROOT, check=True)
    work = ROOT / 'build/aom-sanitizer'
    work.mkdir(exist_ok=True)
    prefix = Path(os.environ.get('LIBAVIF_RS_LLVM_PREFIX', ROOT / 'build/toolchain/llvm@16/16.0.6_1'))
    compiler = str(prefix / 'bin/clang')
    environment = os.environ.copy()
    environment['DYLD_LIBRARY_PATH'] = str(prefix / 'lib') + ':/opt/homebrew/lib'
    sysroot = Path(subprocess.check_output(['rustc', '--print', 'sysroot'], text=True).strip())
    runtime = sysroot / 'lib/rustlib/aarch64-apple-darwin/lib'
    dylib = runtime / 'librustc-nightly_rt.asan.dylib'
    if not dylib.exists():
        raise SystemExit('Missing matching Rust ASan runtime')
    reference = work / 'libaom-reference.a'
    candidate = work / 'target/aarch64-apple-darwin/release/libaom.a'
    record_path = work / 'build.json'
    files = ['provenance/aom-source.json', 'crates/aom/TRANSLATION.json',
             *(str(path.relative_to(ROOT)) for path in sorted((ROOT / 'crates/aom/src').rglob('*.rs'))),
             'crates/aom/build.rs', 'crates/aom/Cargo.toml', 'Cargo.toml', '../../Cargo.toml', '../../Cargo.lock', '../../rust-toolchain.toml',
             'build/aom-native-release/library-compile-commands.json', 'tools/aom_sanitizer.py']
    key = hashlib.sha256(json.dumps({name: digest(ROOT / name) for name in files}, sort_keys=True).encode()
                         + subprocess.check_output(['rustc', '-vV']) + dylib.read_bytes()
                         + subprocess.check_output([compiler, '--version'], env=environment)).hexdigest()
    cached = json.loads(record_path.read_text()) if record_path.exists() else {}
    if (cached.get('key') != key or not reference.exists() or not candidate.exists()
            or cached.get('original_sha256') != digest(reference)
            or cached.get('rust_sha256') != digest(candidate)):
        entries = library_entries(ROOT / 'build/aom-native-release')
        if len(entries) != LIBRARY_UNITS:
            raise SystemExit('Missing complete original sanitizer source closure')

        def compile_unit(item):
            index, entry = item
            flags = compiler_flags(entry)[1:]
            output = work / f'reference-{index:03d}.o'
            subprocess.run([compiler, *flags, '-fsanitize=address', '-fno-omit-frame-pointer',
                            '-c', entry['file'], '-o', output], cwd=entry['directory'], env=environment, check=True)
            return output

        with ThreadPoolExecutor(max_workers=2) as executor:
            objects = list(executor.map(compile_unit, enumerate(entries)))
        reference.unlink(missing_ok=True)
        subprocess.run(['ar', 'rcs', reference, *objects], check=True)
        rust_environment = environment.copy()
        rust_environment.pop('DYLD_LIBRARY_PATH', None)
        rust_environment.pop('RUSTFLAGS', None)
        rust_environment['CARGO_ENCODED_RUSTFLAGS'] = '\x1f'.join([
            '-Zsanitizer=address', '-Zexternal-clangrt', '-Cforce-frame-pointers=yes',
            '-Lnative=' + str(runtime), '-ldylib=rustc-nightly_rt.asan',
            '-Clink-arg=-Wl,-rpath,' + str(runtime), '--cfg', 'libavif_rs_asan'])
        subprocess.run(['cargo', 'rustc', '-p', 'ferrisma-libaom', '--release', '--locked', '--lib',
                        '--features', 'c-abi', '--crate-type', 'staticlib',
                        '--target', 'aarch64-apple-darwin', '--target-dir', work / 'target'],
                       cwd=ROOT, env=rust_environment, check=True)
        record = dict(key=key, original_translation_units=len(entries),
                      compiler=subprocess.check_output([compiler, '--version'], env=environment, text=True).splitlines()[0],
                      original_sha256=digest(reference), rust_sha256=digest(candidate), runtime_sha256=digest(dylib),
                      original_release_preprocessing=True, sanitizer='address')
        record_path.write_text(json.dumps(record, indent=2) + '\n')
    link = ['-fno-sanitize=address', '-L' + str(runtime), '-lrustc-nightly_rt.asan',
            '-Wl,-rpath,' + str(runtime)]
    return reference, candidate, compiler, environment, link


def native_runtime():
    """Return the selected nightly's ASan runtime and its native consumer link flags."""
    import platform
    if sys.platform == 'darwin' and platform.machine() == 'arm64':
        triple, name = 'aarch64-apple-darwin', 'librustc-nightly_rt.asan.dylib'
    elif sys.platform == 'linux' and platform.machine() == 'x86_64':
        triple, name = 'x86_64-unknown-linux-gnu', 'librustc-nightly_rt.asan.a'
    else:
        raise SystemExit('The ASan checks require native macOS ARM64 or GNU Linux x86-64')
    sysroot = Path(subprocess.check_output(['rustc', '--print', 'sysroot'], text=True).strip())
    directory = sysroot / f'lib/rustlib/{triple}/lib'
    runtime = directory / name
    if not runtime.is_file():
        raise SystemExit(f'The selected nightly toolchain has no matching ASan runtime: {runtime}')
    if triple == 'aarch64-apple-darwin':
        link = ['-fno-sanitize=address', '-L' + str(directory), '-lrustc-nightly_rt.asan',
                '-Wl,-rpath,' + str(directory)]
    else:
        # ELF uses the static runtime. Link it once into each original executable,
        # as rustc does for instrumented Rust executables; never mix in Clang's.
        link = ['-fno-sanitize=address', '-Wl,--whole-archive', str(runtime), '-Wl,--no-whole-archive',
                '-lpthread', '-lrt', '-lm', '-ldl']
    return triple, runtime, link


def llvm_prefix():
    default = ROOT / 'build/toolchain/llvm@16/16.0.6_1' if sys.platform == 'darwin' else Path('/usr/lib/llvm-16')
    prefix = Path(os.environ.get('LIBAVIF_RS_LLVM_PREFIX', default))
    compiler = prefix / 'bin/clang'
    if not compiler.is_file():
        raise SystemExit('The ASan checks require LLVM 16; set LIBAVIF_RS_LLVM_PREFIX to its installation prefix')
    version = subprocess.check_output([compiler, '--version'], text=True,
                                      env=dict(os.environ, DYLD_LIBRARY_PATH=str(prefix / 'lib') + ':/opt/homebrew/lib')).splitlines()[0]
    if ' version 16.' not in version:
        raise SystemExit(f'The ASan checks require LLVM 16: {version}')
    return prefix
