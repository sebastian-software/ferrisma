#!/usr/bin/env python3
"""Compare allocation and worker-thread failures in single- and multi-threaded codec runs."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

from build_aom import LIBRARY_UNITS, library_entries
from aom_sanitizer import instrumented_libraries

ROOT = Path(__file__).resolve().parents[1]

ALLOC_HOOKS = ['malloc', 'calloc', 'realloc', 'free']
THREAD_HOOKS = ['pthread_create', 'pthread_attr_init', *ALLOC_HOOKS]

ALLOC_MODES = {
    'single': ['encoder', 'decoder'],
    'mt': ['mt-encoder', 'mt-decoder', 'mt-inter-encoder', 'tune-iq-mt-encoder'],
}
THREAD_MODES = {
    'single': ['encoder', 'decoder'],
    'mt': ['mt-encoder', 'mt-decoder', 'mt-inter-encoder'],
}
ALL_ALLOC_MODES = [*ALLOC_MODES['single'], *ALLOC_MODES['mt']]
ALL_THREAD_MODES = [*THREAD_MODES['single'], *THREAD_MODES['mt']]
THREAD_TARGET_HOOKS = ['pthread_create', 'pthread_attr_init']

MT_ENCODER_MODES = frozenset({'mt-encoder', 'mt-inter-encoder', 'tune-iq-mt-encoder'})

# Upstream libaom 3.15.2 (`av1/encoder/ethread.c:253-270`, `av1_row_mt_mem_alloc`)
# sets `enc_row_mt->allocated_tile_cols` and `allocated_tile_rows` only after the
# per-tile allocation loop completes. When OOM occurs mid-loop, `av1_row_mt_mem_dealloc`
# iterates 0 times and leaves the already-allocated earlier tile sync objects live.
# Both C and Rust preserve this identical upstream behavior (ADR 0041 / ADR 0059);
# every other allocation site in all single- and multi-threaded modes must have live == 0.
UPSTREAM_ROW_MT_ALLOC_LEAK_LOCATIONS = {
    'Failed to allocate row_mt_sync->mutex_': 184,
    'Failed to allocate row_mt_sync->cond_': 192,
    'Failed to allocate row_mt_sync->num_finished_cols': 201,
    'Failed to allocate this_tile->row_ctx': 265,
}
UPSTREAM_ROW_MT_ALLOC_LEAK_DETAILS = frozenset(UPSTREAM_ROW_MT_ALLOC_LEAK_LOCATIONS)

# In upstream libaom (`av1/encoder/bitstream.c`, `write_modes` / `pack_bs_mt`),
# OOM during bitstream packing surfaces `AOM_CODEC_ERROR` (1) with detail
# `Error writing modes`, while adjacent `mt-inter-encoder` allocations surface
# `AOM_CODEC_MEM_ERROR` (2).
BITSTREAM_PACK_ERROR_DETAILS = frozenset({'Error writing modes'})


def find_objcopy(darwin, root=ROOT, env=None):
    """Locate llvm-objcopy (macOS) or objcopy (Linux)."""
    env = os.environ if env is None else env
    if darwin:
        candidates = []
        if 'LIBAVIF_RS_LLVM_PREFIX' in env:
            candidates.append(Path(env['LIBAVIF_RS_LLVM_PREFIX']) / 'bin/llvm-objcopy')
        candidates.append(root / 'build/toolchain/llvm@16/16.0.6_1/bin/llvm-objcopy')
        which_objcopy = shutil.which('llvm-objcopy')
        if which_objcopy:
            candidates.append(Path(which_objcopy))
        candidates.extend([
            Path('/opt/homebrew/opt/llvm@16/bin/llvm-objcopy'),
            Path('/opt/homebrew/opt/llvm/bin/llvm-objcopy'),
            Path('/usr/local/opt/llvm@16/bin/llvm-objcopy'),
            Path('/usr/local/opt/llvm/bin/llvm-objcopy'),
        ])
        for candidate in candidates:
            if candidate.is_file():
                return str(candidate), candidate.parents[1]
        raise SystemExit('Fault observation requires llvm-objcopy or objcopy')
    found = shutil.which('objcopy') or shutil.which('llvm-objcopy')
    if not found or not Path(found).is_file():
        raise SystemExit('Fault observation requires llvm-objcopy or objcopy')
    return found, Path(found).parents[1]


def select_modes(thread_failures, mode_group='all', explicit_modes=None):
    """Resolve the ordered list of fault-sweep modes."""
    valid = ALL_THREAD_MODES if thread_failures else ALL_ALLOC_MODES
    groups = THREAD_MODES if thread_failures else ALLOC_MODES
    if explicit_modes:
        unknown = [mode for mode in explicit_modes if mode not in valid]
        if unknown:
            raise SystemExit(f'Unknown fault-sweep mode(s): {", ".join(unknown)}')
        return list(dict.fromkeys(explicit_modes))
    if mode_group == 'all':
        return list(valid)
    if mode_group in groups:
        return list(groups[mode_group])
    raise SystemExit(f'Unknown mode group: {mode_group}')


def select_thread_hooks(hook_choice):
    """Resolve which worker-thread hooks to fault in thread-failure mode."""
    if hook_choice == 'all':
        return list(THREAD_TARGET_HOOKS)
    if hook_choice in THREAD_TARGET_HOOKS:
        return [hook_choice]
    raise SystemExit(f'Unknown thread hook target: {hook_choice}')


def resolve_alloc_scope(mode, scope_choice):
    """Choose deterministic allocation fault scope for a mode."""
    if scope_choice != 'auto':
        return scope_choice
    return 'main' if mode in MT_ENCODER_MODES else 'all'


def comparable_outcome(value, multithreaded=False, allow_call_variance=False):
    """Extract deterministic fields for C-vs-Rust parity comparison."""
    result = dict(value)
    if multithreaded:
        # Worker-thread scheduling determines how many tiles worker threads claim
        # before the main thread finishes; keep it in the JSON report for
        # observability while comparing deterministic codec and leak outcomes.
        result.pop('thread_alloc_calls', None)
    if allow_call_variance:
        result.pop('calls', None)
        result.pop('main_alloc_calls', None)
    return result


def _matches_upstream_row_mt_alloc_detail(detail):
    """Match libaom 3.15.2's documented av1_row_mt_mem_alloc OOM detail strings.

    Release builds emit the plain message; debug builds append
    ` at <path>/ethread.c:<line>` for the exact known allocation lines.
    """
    if detail in UPSTREAM_ROW_MT_ALLOC_LEAK_LOCATIONS:
        return True
    match = re.fullmatch(r'(.+?) at (.+):(\d+)', detail)
    if not match:
        return False
    base_detail, raw_path, line_str = match.groups()
    expected_line = UPSTREAM_ROW_MT_ALLOC_LEAK_LOCATIONS.get(base_detail)
    if expected_line is None or int(line_str) != expected_line:
        return False
    norm_path = raw_path.replace('\\', '/')
    return norm_path == 'ethread.c' or norm_path.endswith('/ethread.c')


def is_known_upstream_row_mt_leak(mode, value, thread_failures=False):
    """Return True iff `value` matches libaom 3.15.2's documented av1_row_mt_mem_alloc OOM leak."""
    detail = value.get('detail') or ''
    return (
        not thread_failures
        and mode in MT_ENCODER_MODES
        and value.get('live', 0) > 0
        and value.get('operation') == 2
        and value.get('destroy') == 0
        and not value.get('unknown_frees')
        and _matches_upstream_row_mt_alloc_detail(detail)
    )


def validate_baseline(mode, values, labels, multithreaded=False, thread_failures=False):
    """Validate clean baseline execution (failure_point=0) for one or two implementations."""
    first = values[0]
    allow_call_variance = multithreaded and not thread_failures and mode in MT_ENCODER_MODES
    if len(values) > 1 and (
        comparable_outcome(values[0], multithreaded, allow_call_variance)
        != comparable_outcome(values[1], multithreaded, allow_call_variance)
    ):
        raise SystemExit(f'Baseline differs between {labels}: {mode}: {values}')
    for val in values:
        if val['init'] or val['operation'] or val['destroy'] or val['live'] or not val['calls']:
            raise SystemExit(f'Baseline failed or leaked: {mode}: {values}')
        if val.get('unknown_frees'):
            raise SystemExit(f'Baseline observed unknown frees: {mode}: {values}')


def validate_fault_record(mode, index, values, labels, thread_failures=False,
                          multithreaded=False, work=None, record=None):
    """Validate one injected fault point (failure_point=index) across implementations.

    Returns a status string:
      - 'ok': fault injected and cleaned up with live == 0
      - 'known_upstream_leak': fault matched libaom 3.15.2's documented
        `av1_row_mt_mem_alloc` OOM leak (paired C == Rust parity still enforced)
      - 'unreached_tail': multi-threaded encoder scheduling finished in fewer
        than `index` calls with 0 leaks (never allowed for single-threaded or
        thread-creation sweeps)
    """
    is_mt_enc_alloc = multithreaded and not thread_failures and mode in MT_ENCODER_MODES
    if is_mt_enc_alloc and all(
        v['failures'] == 0 and v['calls'] < index
        and v['init'] == 0 and v['operation'] == 0 and v['destroy'] == 0
        and v['live'] == 0 and not v.get('unknown_frees')
        for v in values
    ):
        return 'unreached_tail'

    if is_mt_enc_alloc and len(values) > 1 and any(v['failures'] == 0 and v['calls'] < index for v in values):
        # One implementation finished cleanly in fewer main-thread calls while the
        # other hit `index` at the work-queue tail; verify the early side succeeded
        # cleanly, the tail side injected 1 fault and surfaced a clean codec error,
        # and both stayed leak-free.
        for v in values:
            if v.get('unknown_frees'):
                raise SystemExit(f'Unobserved allocation ownership: {mode}/{index}: {v}')
            if v['live'] and not is_known_upstream_row_mt_leak(mode, v, thread_failures=thread_failures):
                raise SystemExit(f'Fault scenario retains codec allocations: {mode}/{index}: {v}')
            if v['failures'] == 0 and v['calls'] < index:
                if v['init'] or v.get('control', 0) or v['operation'] or v['destroy']:
                    raise SystemExit(f'Unreached tail failed unexpectedly: {mode}/{index}: {v}')
            else:
                if v['failures'] != 1:
                    raise SystemExit(f'Expected exactly 1 injected fault: {mode}/{index}: {v}')
                if v['destroy'] != 0 or (v['init'] == 0 and v.get('control', 0) == 0 and v['operation'] == 0):
                    raise SystemExit(f'Tail fault did not surface a clean codec error: {mode}/{index}: {v}')
        return 'unreached_tail'

    first = values[0]
    if len(values) > 1:
        c_cmp = comparable_outcome(values[0], multithreaded)
        r_cmp = comparable_outcome(values[1], multithreaded)
        if c_cmp != r_cmp:
            # In a multi-frame MT inter encode (`mt-inter-encoder`), frame 0's
            # parallel bitstream packing (`pack_bs_mt`) can split 1-3 tile
            # allocations differently between main and worker threads, shifting
            # frame 1's main-thread counter by 1-3 adjacent allocation sites.
            # When worker allocation counts actually diverged, still require
            # identical status codes (except when shifting across upstream
            # bitstream packing, where `Error writing modes` returns
            # `AOM_CODEC_ERROR` (1) vs `AOM_CODEC_MEM_ERROR` (2)) and zero-leak
            # outcomes (`init`, `control`, `destroy`, `failures`, `live`,
            # `live_bytes`, `unknown_frees`).
            worker_split_shifted = (
                not thread_failures
                and mode == 'mt-inter-encoder'
                and values[0].get('thread_alloc_calls') != values[1].get('thread_alloc_calls')
                and values[0].get('live') == 0
                and values[1].get('live') == 0
            )
            if worker_split_shifted:
                c_no_detail = dict(c_cmp)
                r_no_detail = dict(r_cmp)
                for key in ('detail', 'calls', 'main_alloc_calls'):
                    c_no_detail.pop(key, None)
                    r_no_detail.pop(key, None)
                c_op = c_no_detail.get('operation')
                r_op = r_no_detail.get('operation')
                if {c_op, r_op} == {1, 2}:
                    op1_detail = (
                        values[0].get('detail') if c_op == 1 else values[1].get('detail')
                    ) or ''
                    if op1_detail in BITSTREAM_PACK_ERROR_DETAILS:
                        c_no_detail.pop('operation', None)
                        r_no_detail.pop('operation', None)
                matches = (c_no_detail == r_no_detail)
            else:
                matches = False
            if not matches:
                if work is not None and record is not None:
                    (work / 'mismatch.json').write_text(json.dumps(record, indent=2) + '\n')
                kind = 'Thread creation' if thread_failures else 'Allocation'
                raise SystemExit(f'{kind} failure behavior differs: {mode}/{index}: {values}')
    if first['failures'] != 1:
        if work is not None and record is not None:
            (work / 'mismatch.json').write_text(json.dumps(record, indent=2) + '\n')
        raise SystemExit(f'Expected exactly 1 injected fault: {mode}/{index}: {values}')
    if first.get('unknown_frees'):
        raise SystemExit(f'Unobserved allocation ownership: {mode}/{index}: {first}')
    if first['live']:
        if is_known_upstream_row_mt_leak(mode, first, thread_failures=thread_failures):
            return 'known_upstream_leak'
        if work is not None and record is not None:
            (work / 'mismatch.json').write_text(json.dumps(record, indent=2) + '\n')
        raise SystemExit(f'Fault scenario retains codec allocations: {mode}/{index}: {first}')
    return 'ok'


def build_parser():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--debug', action='store_true')
    parser.add_argument('--asan', action='store_true')
    parser.add_argument('--thread-failures', action='store_true')
    parser.add_argument('--rust-only', action='store_true',
                        help='Sweep the Rust libaom archive standalone without a C reference build')
    parser.add_argument('--modes', choices=['all', 'single', 'mt'], default='all',
                        help='Mode group to sweep when --mode is not passed (default: all)')
    parser.add_argument('--mode', action='append', dest='explicit_modes',
                        help='Specific mode(s) to run (repeatable)')
    parser.add_argument('--alloc-scope', choices=['auto', 'all', 'main', 'worker'], default='auto',
                        help='Allocation fault scope: auto uses main for MT encoders and all otherwise')
    parser.add_argument('--thread-hook', choices=['all', 'pthread_create', 'pthread_attr_init'],
                        default='all',
                        help='Thread hook(s) to fault when --thread-failures is set (default: all)')
    parser.add_argument('--jobs', type=int, default=2,
                        help='Concurrent fault-point subprocesses (default: 2)')
    parser.add_argument('--max-sites', type=int, default=0,
                        help='Optional cap on swept fault sites per mode (0 = exhaustive)')
    return parser


def main(argv=None):
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.asan and args.debug:
        parser.error('The sanitizer configuration retains original Release preprocessing')
    if args.asan and args.rust_only:
        parser.error('--asan requires the paired sanitizer runtime build')
    if args.jobs < 1:
        parser.error('--jobs must be at least 1')
    if args.max_sites < 0:
        parser.error('--max-sites must be non-negative')

    profile = 'debug' if args.debug else 'release'
    darwin = sys.platform == 'darwin'
    kind = 'thread-faults' if args.thread_failures else 'faults'
    hooks = THREAD_HOOKS if args.thread_failures else ALLOC_HOOKS
    modes = select_modes(args.thread_failures, args.modes, args.explicit_modes)
    thread_hooks = select_thread_hooks(args.thread_hook) if args.thread_failures else [None]

    work = ROOT / (f'build/aom-{kind}-{profile}'
                   + ('-asan' if args.asan else '')
                   + ('-rust-only' if args.rust_only else ''))
    work.mkdir(parents=True, exist_ok=True)
    reference = (ROOT / f'build/aom-native-{profile}').resolve()
    archive = ROOT.parents[1] / f'target/{profile}/libaom.a'
    if not archive.is_file():
        raise SystemExit(f'Missing Rust archive {archive}; build ferrisma-libaom first')

    compiler, runtime = os.environ.get('CC', 'cc'), []
    objcopy, prefix = find_objcopy(darwin)
    environment = os.environ.copy()
    if darwin:
        lib_dir = prefix / 'lib'
        dyld_parts = [str(lib_dir)] if lib_dir.is_dir() else []
        if Path('/opt/homebrew/lib').is_dir():
            dyld_parts.append('/opt/homebrew/lib')
        if environment.get('DYLD_LIBRARY_PATH'):
            dyld_parts.append(environment['DYLD_LIBRARY_PATH'])
        if dyld_parts:
            environment['DYLD_LIBRARY_PATH'] = ':'.join(dyld_parts)

    leading = '_' if darwin else ''
    changes = [argument for name in hooks for argument in
               ['--redefine-sym', f'{leading}{name}={leading}port_aom_{name}']]

    originals = []
    if not args.rust_only:
        originals = [Path(entry['directory']) / entry['output'] for entry in library_entries(reference)]
        if args.asan:
            c_archive, archive, compiler, _, runtime = instrumented_libraries()
            directory = work / 'c-original-objects'
            directory.mkdir(exist_ok=True)
            originals = []
            for member in subprocess.check_output(['ar', '-t', c_archive], text=True).splitlines():
                if member.endswith('.o'):
                    target = directory / member
                    target.write_bytes(subprocess.check_output(['ar', '-p', c_archive, member]))
                    originals.append(target)
        if len(originals) != LIBRARY_UNITS:
            raise SystemExit('Incomplete C codec object closure')

    members = [name for name in subprocess.check_output(['ar', '-t', archive], text=True).splitlines()
               if name.startswith(('aom.', 'aom-')) and name.endswith('.rcgu.o')]
    if not members:
        raise SystemExit('Incomplete Rust codec object closure')
    extracted = work / 'rust-original-objects'
    extracted.mkdir(exist_ok=True)
    for stale in extracted.glob('*.o'):
        stale.unlink()
    rust = []
    for member in members:
        target = extracted / member
        target.write_bytes(subprocess.check_output(['ar', '-p', archive, member]))
        rust.append(target)

    native = ['-lm', '-lpthread', *(['-lresolv', '-liconv'] if darwin else ['-ldl', '-lrt', '-lutil'])]
    source = ROOT / ('tests/ports/aom_thread_faults.c' if args.thread_failures else 'tests/ports/aom_faults.c')
    caller = work / 'caller.o'
    subprocess.run([compiler, '-std=c11', '-g', '-I', ROOT / 'upstream/aom',
                    *(['-fsanitize=address', '-fno-omit-frame-pointer'] if args.asan else []),
                    '-c', source, '-o', caller], env=environment, check=True)

    targets = [('rust', rust)] if args.rust_only else [('c', originals), ('rust', rust)]
    labels = [label for label, _ in targets]
    for label, inputs in targets:
        directory = work / f'{label}-objects'
        directory.mkdir(exist_ok=True)
        for stale in directory.glob('*.o'):
            stale.unlink()
        objects = []
        for index, original in enumerate(inputs):
            target = directory / f'{index:03d}.o'
            subprocess.run([objcopy, *changes, original, target], env=environment, check=True)
            objects.append(target)
        undefined = subprocess.check_output(['nm', '-u', *objects], text=True)
        if any(line.split()[-1] in {leading + name for name in hooks}
               for line in undefined.splitlines() if line.split()):
            raise SystemExit('A hooked symbol reference remains unobserved in codec objects')
        linkmap = work / f'{label}.map'
        mapping = f'-Wl,-map,{linkmap}' if darwin else f'-Wl,-Map,{linkmap}'
        subprocess.run([compiler, caller, *objects, *([archive] if label == 'rust' else []), *native,
                        *runtime, mapping, '-o', work / label], env=environment, check=True)
        if label == 'rust' and re.search(re.escape(archive.name.encode()) + rb'\(aom[.-]', linkmap.read_bytes()):
            raise SystemExit('An unobserved Rust codec member entered the fault oracle')

    fixtures = {}
    if 'decoder' in modes:
        cli_fixture = ROOT / f'build/aom-cli-{profile}' / (
            'inter-threaded-c.ivf' if args.thread_failures else 'intra-8-420-c.ivf')
        if cli_fixture.is_file():
            fixtures['decoder'] = cli_fixture
        elif args.rust_only:
            generated = work / ('mt-128x128-4tiles.ivf' if args.thread_failures else 'intra-32x32-rust.ivf')
            gen_mode = 'generate-mt' if args.thread_failures else 'generate-single'
            subprocess.run([work / 'rust', gen_mode, '0', generated], env=environment, check=True)
            fixtures['decoder'] = generated
        else:
            raise SystemExit('Run check_aom_cli.py for the independent decoder input first')

    if 'mt-decoder' in modes:
        mt_fixture = work / 'mt-128x128-4tiles.ivf'
        primary = 'rust' if args.rust_only else 'c'
        subprocess.run([work / primary, 'generate-mt', '0', mt_fixture], env=environment, check=True)
        if not args.rust_only:
            rust_fixture = work / 'mt-128x128-4tiles-rust.ivf'
            subprocess.run([work / 'rust', 'generate-mt', '0', rust_fixture], env=environment, check=True)
            if mt_fixture.read_bytes() != rust_fixture.read_bytes():
                raise SystemExit('Multi-tile IVF fixture generated by C and Rust differs')
        fixtures['mt-decoder'] = mt_fixture

    placeholder_fixture = next(iter(fixtures.values()), work / 'unused.ivf')

    def run_once(label, mode, index, hook_name, scope):
        fixture = fixtures.get(mode, placeholder_fixture)
        command = [work / label, mode, str(index), fixture]
        if args.thread_failures and hook_name:
            command.append(hook_name)
        elif not args.thread_failures and scope:
            command.append(scope)
        result = subprocess.run(command, env=environment, stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE, timeout=60)
        if result.returncode:
            (work / 'failure.log').write_bytes(result.stdout + result.stderr)
            raise SystemExit(
                f'Fault caller failed: {label}/{mode}/{hook_name or scope}/{index}: {result.returncode}')
        value = json.loads(result.stdout)
        if value.get('unknown_frees'):
            raise SystemExit(f'Unobserved allocation ownership: {label}/{mode}/{index}: {value}')
        return value

    records = []
    mode_summaries = []
    for hook_name in thread_hooks:
        for mode in modes:
            scope = None if args.thread_failures else resolve_alloc_scope(mode, args.alloc_scope)
            is_mt = mode not in ('encoder', 'decoder') or args.thread_failures
            baseline = [run_once(label, mode, 0, hook_name, scope) for label in labels]
            validate_baseline(mode, baseline, labels, multithreaded=is_mt,
                              thread_failures=args.thread_failures)
            total_sites = min(v['calls'] for v in baseline)
            sweep_sites = min(total_sites, args.max_sites) if args.max_sites else total_sites
            base_record = dict(mode=mode, hook=hook_name or f'alloc:{scope}', failure_point=0,
                               **({'original': baseline[0], 'rust': baseline[1]}
                                  if not args.rust_only else {'rust': baseline[0]}))
            records.append(base_record)

            def evaluate_site(site_index):
                attempts = 3 if (not args.rust_only and not args.thread_failures and mode in MT_ENCODER_MODES) else 1
                vals = None
                rec = None
                for _ in range(attempts):
                    vals = [run_once(label, mode, site_index, hook_name, scope) for label in labels]
                    rec = dict(mode=mode, hook=hook_name or f'alloc:{scope}', failure_point=site_index,
                               **({'original': vals[0], 'rust': vals[1]}
                                  if not args.rust_only else {'rust': vals[0]}))
                    if len(vals) == 1:
                        break
                    if comparable_outcome(vals[0], is_mt) == comparable_outcome(vals[1], is_mt):
                        break
                    if vals[0].get('thread_alloc_calls') == vals[1].get('thread_alloc_calls'):
                        # Identical worker participation yet different outcome: real mismatch.
                        break
                return site_index, vals, rec

            error_sites = 0
            known_upstream_leaks = 0
            unreached_tail_sites = 0
            if args.jobs == 1 or sweep_sites <= 1:
                results = [evaluate_site(i) for i in range(1, sweep_sites + 1)]
            else:
                with ThreadPoolExecutor(max_workers=args.jobs) as executor:
                    results = list(executor.map(evaluate_site, range(1, sweep_sites + 1)))

            for site_index, vals, rec in results:
                records.append(rec)
                outcome = validate_fault_record(mode, site_index, vals, labels,
                                                thread_failures=args.thread_failures,
                                                multithreaded=is_mt, work=work, record=rec)
                if outcome == 'known_upstream_leak':
                    known_upstream_leaks += 1
                elif outcome == 'unreached_tail':
                    unreached_tail_sites += 1
                if vals[0]['init'] != 0 or vals[0]['control'] > 0 or vals[0]['operation'] != 0:
                    error_sites += 1

            mode_summaries.append(dict(
                mode=mode,
                hook=hook_name or f'alloc:{scope}',
                multithreaded=is_mt,
                baseline_calls=total_sites,
                swept_sites=sweep_sites,
                injected_sites=sweep_sites - unreached_tail_sites,
                unreached_tail_sites=unreached_tail_sites,
                error_propagated_sites=error_sites,
                unexpected_leaked_sites=0,
                known_upstream_leak_sites=known_upstream_leaks,
                main_alloc_calls=baseline[0].get('main_alloc_calls', 0),
                thread_alloc_calls=baseline[0].get('thread_alloc_calls', 0),
            ))
            noun = f'{hook_name} failures' if args.thread_failures else f'allocation ({scope}) failures'
            status = 'match' if not args.rust_only else 'passed cleanly'
            leak_note = (f', {known_upstream_leaks} known upstream av1_row_mt_mem_alloc leak sites'
                         if known_upstream_leaks else ', 0 leaks')
            print(f'{mode}: baseline ({total_sites} calls) and {sweep_sites} {noun} '
                  f'{status} ({error_sites} surfaced codec error{leak_note})',
                  flush=True)

    input_digests = {name: hashlib.sha256(path.read_bytes()).hexdigest()
                     for name, path in sorted(fixtures.items()) if path.is_file()}
    report = dict(
        profile=profile,
        target='macOS ARM64' if darwin else 'GNU Linux x86-64',
        rust_only=args.rust_only,
        sanitizer='address' if args.asan else None,
        caller_instrumented=args.asan,
        hooks=hooks,
        thread_fault_hooks=thread_hooks if args.thread_failures else [],
        alloc_scope=None if args.thread_failures else args.alloc_scope,
        modes=modes,
        single_threaded=all(m in ('encoder', 'decoder') for m in modes) and not args.thread_failures,
        multithreaded=any(m not in ('encoder', 'decoder') for m in modes) or args.thread_failures,
        codec_allocation_ownership_observed=True,
        paired_scenarios=len(records),
        mode_summaries=mode_summaries,
        original_translation_units=len(originals),
        rewritten_rust_codegen_objects=len(rust),
        source_sha256=hashlib.sha256(source.read_bytes()).hexdigest(),
        input_sha256=next(iter(input_digests.values()), None),
        input_digests=input_digests,
        rust_runtime_and_unwind_payload_unhooked=True,
        records=records,
    )
    (work / 'summary.json').write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
