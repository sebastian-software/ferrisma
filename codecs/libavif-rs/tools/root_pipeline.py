#!/usr/bin/env python3
"""Run observable native root build and validation phases with shared commands.

The original consumers link the real package archives. For AddressSanitizer
parity run `--phase all --profile release --tier full --sanitizer address`.
The decisions are in ADRs 0050, 0052, and 0054. Native Linux and macOS runs
never share headers or CMake caches.
"""
import argparse
from pathlib import Path
import platform
import shlex
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def run(command):
    command = [str(value) for value in command]
    print('+ ' + shlex.join(command), flush=True)
    subprocess.run(command, cwd=ROOT, check=True)


def parse_args(argv=None, system=None, machine=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--phase', choices=['all', 'references', 'consumers', 'validate'], default='all')
    parser.add_argument('--profile', choices=['both', 'release', 'debug'], default='release')
    parser.add_argument('--tier', choices=['prepare', 'smoke', 'regression', 'full'], default='smoke')
    parser.add_argument('--jobs', type=int, default=2)
    parser.add_argument('--sanitizer', choices=['none', 'address'], default='none',
                        help='Also build and compare separately instrumented original C and Rust consumers')
    args = parser.parse_args(argv)
    if args.jobs < 1:
        parser.error('--jobs must be positive')
    if args.sanitizer != 'none' and (args.profile != 'release' or args.tier != 'full'):
        parser.error('Root sanitizer parity uses original Release preprocessing and the complete original suite')
    host_system = platform.system() if system is None else system
    host_machine = platform.machine() if machine is None else machine
    if (host_system, host_machine) == ('Linux', 'x86_64'):
        native, triple = 'linux', 'x86_64-unknown-linux-gnu'
    elif (host_system, host_machine) == ('Darwin', 'arm64'):
        native, triple = 'macos', 'aarch64-apple-darwin'
    else:
        parser.error('Native root preparation currently requires GNU Linux x86-64 or macOS ARM64')
    return args, native, triple


def plan_commands(args, native, triple):
    phases = ['references', 'consumers', 'validate'] if args.phase == 'all' else [args.phase]
    plan = []
    for phase in phases:
        if args.tier == 'prepare' and phase in ['consumers', 'validate']:
            continue
        for profile in (['release', 'debug'] if args.profile == 'both' else [args.profile]):
            debug = ['--debug'] if profile == 'debug' else []
            original_debug = ['--upstream-debug'] if profile == 'debug' else []
            # The golden records name these directories.
            baseline = f'build/root-c-{native}-{profile}-default'
            candidate = f'build/root-rust-production-{native}-{profile}-default'
            # The sanitized consumers are separate builds.
            asan = args.sanitizer == 'address'
            references = f'build/root-references-{triple}-{profile}'
            commands = []
            if phase == 'references':
                commands.append(['python3', 'tools/build_root_references.py', '--jobs', args.jobs, *debug])
                commands.append(['python3', 'tools/build_aom.py', '--jobs', args.jobs, '--library-only', *debug])
                commands.append(['python3', 'tools/build.py', 'baseline', '--fetch-deps', '--jobs', args.jobs,
                                 *debug, *original_debug, '--aom-reference-build', f'build/aom-native-{profile}',
                                 '--root-references', references, '--build-dir', baseline])
                if asan:
                    commands.append(['python3', 'tools/aom_sanitizer.py', '--root-reference'])
                    commands.append(['python3', 'tools/build.py', 'baseline', '--asan', '--instrumented-aom-reference',
                                     '--jobs', args.jobs, '--root-references', references,
                                     '--build-dir', baseline + '-asan'])
            elif phase == 'consumers':
                commands.append(['python3', 'tools/build.py', 'port', '--jobs', args.jobs, *debug, *original_debug,
                                 *(['--asan'] if asan else []), '--root-references', references,
                                 '--owned-production',
                                 '--build-dir', candidate + ('-asan' if asan else '')])
            elif asan:
                commands.append(['python3', 'tools/validate_root_profile.py', '--baseline', baseline + '-asan',
                                 '--port', candidate + '-asan', '--reference-baseline', baseline, '--sanitizer', 'address',
                                 '--profile', profile, '--tier', args.tier, '--jobs', args.jobs])
            else:
                commands.append(['python3', 'tools/validate_root_profile.py', '--baseline', baseline, '--port', candidate,
                                 '--profile', profile, '--tier', args.tier, '--jobs', args.jobs])
            plan.append((phase, profile, commands))
    return plan


def main():
    args, native, triple = parse_args()
    for phase, profile, commands in plan_commands(args, native, triple):
        print(f'Native root phase: {native} / {profile} / {phase}', flush=True)
        for command in commands:
            run(command)


if __name__ == '__main__':
    main()
