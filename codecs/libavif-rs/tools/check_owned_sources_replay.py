#!/usr/bin/env python3
"""Verify translated AVIF owned sources replay byte-for-byte from a base commit.

Usage:
    python3 -I tools/check_owned_sources_replay.py --base <git-ref>
    python3 -I tools/check_owned_sources_replay.py --base <git-ref> --head <git-ref>
    python3 -I tools/check_owned_sources_replay.py --base HEAD --force-replay

The frozen C2Rust translations under `codecs/libavif-rs` (libaom, dav1d,
libavif including all profile and variant copies, and SharpYUV) are owned code
(libavif-rs ADR 0059, 2026-11-15 amendment, issue #501): they may change only
through committed, re-runnable tools, never by hand.

Existing per-tool `--check` modes compare each tool's rewrite against the
current tree, and `tools/check_translation.py` checks only that committed files
match digests recorded in the same tree. A hand edit followed by `--rehash` or
`tools/stable_rust.py` would therefore leave those checks green.

This gate closes that gap by replaying from `--base`:
1. Fast path: unless `--force-replay` is set, if no translation manifest,
   manifest-listed translated unit, AOM dispatch header, or declarative tool
   config (`crates/dav1d/dispatch.txt`, `crates/aom/rtcd/{arm64,x86_64}.pl`,
   `tools/stable_rust_edits.json`) changed between `--base` and `--head` (the
   working tree by default), exit 0 immediately.
2. Replay path: materialize `--base`'s `codecs/libavif-rs` tree into an
   isolated temporary directory via `git archive` (never mutating the caller's
   checkout), overlay `--head`'s committed writing tools (`tools/**`) and
   declarative dispatch lists (never overlaying translated sources, manifests,
   or generated dispatch headers), and run the declared writing tools in order:
     1. tools/stable_rust.py
     2. tools/optimize_aom_overheads.py
     3. tools/aom_codec_features.py
     4. tools/enable_aom_dispatch.py (macOS Neon, then --linux x86)
     5. tools/enable_dav1d_dispatch.py --apply
     6. tools/prefix_c_abi_symbols.py
   (Printed x86 SIMD kernels in `crates/aom/src/simd/**` are regenerated from
   scratch from `upstream/aom` by `tools/x86_c2r/assemble.py --check`, which
   runs in CI's workspace job and can also be enabled here via
   `--with-x86-c2r`.)
3. Require every manifest, every manifest-listed translated Rust unit, every
   AOM dispatch header, and the canonical RTCD overlays in `--head` to match
   the replayed output byte for byte. Fail closed on any mismatch.
"""
from __future__ import annotations

import argparse
import difflib
import hashlib
import inspect
import io
import json
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

DECLARED_TOOL_ORDER = (
    'stable_rust',
    'optimize_aom_overheads',
    'aom_codec_features',
    'enable_aom_dispatch',
    'enable_dav1d_dispatch',
    'prefix_c_abi_symbols',
)

CONFIG_TRIGGERS = frozenset({
    'crates/dav1d/dispatch.txt',
    'crates/aom/rtcd/arm64.pl',
    'crates/aom/rtcd/x86_64.pl',
    'tools/stable_rust_edits.json',
})

AOM_OVERLAYS = (
    ('macos', 'crates/aom/rtcd/arm64.pl', 'ported_neon', False),
    ('linux', 'crates/aom/rtcd/x86_64.pl', 'ported_x86', True),
)

X86_SPEC_RE = re.compile(r'^(\w+?)_(sse2|sse3|ssse3|sse4_1|avx2)$')
CRATE_MANIFEST_RE = re.compile(r'^crates/[^/]+/TRANSLATION[^/]*\.json$')
DISPATCH_HEADER_RE = re.compile(
    r'^crates/aom/reference/one-source/(?:macos|linux)/dispatch/.+\.h$'
)
MAX_DIFF_LINES = 40


def is_manifest_path(rel: str) -> bool:
    if rel == 'TRANSLATION.json':
        return True
    if rel.startswith('translations/') and rel.endswith('.json') and rel.count('/') == 1:
        return True
    return bool(CRATE_MANIFEST_RE.fullmatch(rel))


def is_dispatch_header_path(rel: str) -> bool:
    return bool(DISPATCH_HEADER_RE.fullmatch(rel))


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def run_git(repo_root: Path, args: list[str], *, text: bool = False) -> bytes | str:
    proc = subprocess.run(
        ['git', *args],
        cwd=repo_root,
        capture_output=True,
        text=text,
    )
    if proc.returncode != 0:
        err = proc.stderr if text else proc.stderr.decode('utf-8', errors='replace')
        raise SystemExit(f'git {" ".join(args)} failed ({proc.returncode}): {err.strip()}')
    return proc.stdout


def resolve_repo_and_prefix(port_root: Path) -> tuple[Path, str]:
    port_root = port_root.resolve()
    top = run_git(port_root, ['rev-parse', '--show-toplevel'], text=True).strip()
    repo_root = Path(top).resolve()
    try:
        rel = port_root.relative_to(repo_root)
    except ValueError as exc:
        raise SystemExit(f'port root {port_root} is not inside git repository {repo_root}') from exc
    prefix = '' if rel == Path('.') else rel.as_posix()
    return repo_root, prefix


def resolve_commit(repo_root: Path, rev: str) -> str:
    return run_git(repo_root, ['rev-parse', '--verify', f'{rev}^{{commit}}'], text=True).strip()


def to_repo_path(prefix: str, port_rel: str) -> str:
    return f'{prefix}/{port_rel}' if prefix else port_rel


def from_repo_path(prefix: str, repo_rel: str) -> str | None:
    if not prefix:
        return repo_rel
    marker = prefix + '/'
    if repo_rel.startswith(marker):
        return repo_rel[len(marker):]
    return None


class GitRefSnapshot:
    """Read-only view of the port directory at a specific Git commit."""

    def __init__(self, repo_root: Path, prefix: str, rev: str) -> None:
        self.repo_root = repo_root
        self.prefix = prefix
        self.rev = rev
        self.commit = resolve_commit(repo_root, rev)
        self.label = f'{rev} ({self.commit[:12]})' if not rev.startswith(self.commit[:12]) else self.commit[:12]
        self._files: list[str] | None = None

    def list_files(self) -> list[str]:
        if self._files is not None:
            return self._files
        args = ['ls-tree', '-r', '-z', '--name-only', self.commit]
        if self.prefix:
            args += ['--', self.prefix]
        raw = run_git(self.repo_root, args)
        assert isinstance(raw, bytes)
        files = []
        for entry in raw.split(b'\0'):
            if not entry:
                continue
            repo_rel = entry.decode('utf-8')
            port_rel = from_repo_path(self.prefix, repo_rel)
            if port_rel is not None:
                files.append(port_rel)
        self._files = sorted(files)
        return self._files

    def exists(self, port_rel: str) -> bool:
        return port_rel in set(self.list_files())

    def read_bytes(self, port_rel: str) -> bytes:
        repo_rel = to_repo_path(self.prefix, port_rel)
        data = run_git(self.repo_root, ['show', f'{self.commit}:{repo_rel}'])
        assert isinstance(data, bytes)
        return data

    def materialize(self, dest_root: Path) -> Path:
        args = ['archive', '--format=tar', self.commit]
        if self.prefix:
            args.append(self.prefix)
        tar_bytes = run_git(self.repo_root, args)
        assert isinstance(tar_bytes, bytes)
        extract_tar_safely(tar_bytes, dest_root)
        return dest_root / self.prefix if self.prefix else dest_root

    def copy_tree_into(self, port_subdir: str, dest_dir: Path) -> None:
        if dest_dir.exists():
            shutil.rmtree(dest_dir)
        marker = port_subdir.rstrip('/') + '/'
        members = [rel for rel in self.list_files() if rel.startswith(marker)]
        if not members:
            return
        repo_subdir = to_repo_path(self.prefix, port_subdir.rstrip('/'))
        tar_bytes = run_git(self.repo_root, ['archive', '--format=tar', self.commit, repo_subdir])
        assert isinstance(tar_bytes, bytes)
        with tempfile.TemporaryDirectory(prefix='avif-replay-overlay-') as tmp:
            tmp_root = Path(tmp)
            extract_tar_safely(tar_bytes, tmp_root)
            extracted = tmp_root / repo_subdir
            if extracted.exists():
                shutil.copytree(
                    extracted,
                    dest_dir,
                    ignore=shutil.ignore_patterns('__pycache__', '*.pyc', '*.pyo'),
                )


class WorktreeSnapshot:
    """Read-only view of the port directory in the current working tree."""

    def __init__(self, repo_root: Path, prefix: str) -> None:
        self.repo_root = repo_root
        self.prefix = prefix
        self.port_root = repo_root / prefix if prefix else repo_root
        self.label = 'working tree'

    def list_files(self) -> list[str]:
        files = []
        for path in self.port_root.rglob('*'):
            if path.is_file():
                rel = path.relative_to(self.port_root).as_posix()
                if '__pycache__' in path.parts or rel.startswith('target/') or rel.startswith('build/'):
                    continue
                files.append(rel)
        return sorted(files)

    def exists(self, port_rel: str) -> bool:
        return (self.port_root / port_rel).is_file()

    def read_bytes(self, port_rel: str) -> bytes:
        return (self.port_root / port_rel).read_bytes()

    def copy_tree_into(self, port_subdir: str, dest_dir: Path) -> None:
        if dest_dir.exists():
            shutil.rmtree(dest_dir)
        src = self.port_root / port_subdir
        if src.is_dir():
            shutil.copytree(
                src,
                dest_dir,
                ignore=shutil.ignore_patterns('__pycache__', '*.pyc', '*.pyo'),
            )


def extract_tar_safely(tar_bytes: bytes, dest_root: Path) -> None:
    dest_resolved = dest_root.resolve()
    with tarfile.open(fileobj=io.BytesIO(tar_bytes), mode='r:') as tf:
        for member in tf.getmembers():
            if member.isdev() or member.isfifo():
                raise SystemExit(f'Refusing special tar entry: {member.name}')
            target = (dest_root / member.name).resolve()
            if target != dest_resolved and dest_resolved not in target.parents:
                raise SystemExit(f'Refusing tar path outside destination: {member.name}')
        kwargs = {}
        if 'filter' in inspect.signature(tf.extractall).parameters:
            kwargs['filter'] = 'data'
        tf.extractall(dest_root, **kwargs)


def changed_port_paths(
    repo_root: Path,
    prefix: str,
    base: GitRefSnapshot,
    head: GitRefSnapshot | WorktreeSnapshot,
) -> set[str]:
    changed: set[str] = set()
    if isinstance(head, GitRefSnapshot):
        args = ['diff', '--no-renames', '--name-only', '-z', base.commit, head.commit]
        if prefix:
            args += ['--', prefix]
        raw = run_git(repo_root, args)
        assert isinstance(raw, bytes)
        for entry in raw.split(b'\0'):
            if not entry:
                continue
            port_rel = from_repo_path(prefix, entry.decode('utf-8'))
            if port_rel is not None:
                changed.add(port_rel)
        return changed

    # Working tree mode: include tracked diffs vs base commit AND untracked files.
    diff_args = ['diff', '--no-renames', '--name-only', '-z', base.commit]
    if prefix:
        diff_args += ['--', prefix]
    raw_diff = run_git(repo_root, diff_args)
    assert isinstance(raw_diff, bytes)
    for entry in raw_diff.split(b'\0'):
        if not entry:
            continue
        port_rel = from_repo_path(prefix, entry.decode('utf-8'))
        if port_rel is not None:
            changed.add(port_rel)

    untracked_args = ['ls-files', '--others', '--exclude-standard', '-z']
    if prefix:
        untracked_args += ['--', prefix]
    raw_untracked = run_git(repo_root, untracked_args)
    assert isinstance(raw_untracked, bytes)
    for entry in raw_untracked.split(b'\0'):
        if not entry:
            continue
        port_rel = from_repo_path(prefix, entry.decode('utf-8'))
        if port_rel is not None:
            changed.add(port_rel)

    return changed


def discover_manifests_snapshot(snapshot: GitRefSnapshot | WorktreeSnapshot) -> set[str]:
    return {rel for rel in snapshot.list_files() if is_manifest_path(rel)}


def discover_dispatch_headers_snapshot(snapshot: GitRefSnapshot | WorktreeSnapshot) -> set[str]:
    return {rel for rel in snapshot.list_files() if is_dispatch_header_path(rel)}


def discover_manifests_dir(port_dir: Path) -> set[str]:
    found: set[str] = set()
    root_manifest = port_dir / 'TRANSLATION.json'
    if root_manifest.is_file():
        found.add('TRANSLATION.json')
    translations_dir = port_dir / 'translations'
    if translations_dir.is_dir():
        for path in sorted(translations_dir.glob('*.json')):
            if path.is_file():
                found.add(path.relative_to(port_dir).as_posix())
    crates_dir = port_dir / 'crates'
    if crates_dir.is_dir():
        for path in sorted(crates_dir.glob('*/TRANSLATION*.json')):
            if path.is_file():
                found.add(path.relative_to(port_dir).as_posix())
    return found


def discover_dispatch_headers_dir(port_dir: Path) -> set[str]:
    found: set[str] = set()
    for platform in ('macos', 'linux'):
        dispatch_dir = port_dir / 'crates/aom/reference/one-source' / platform / 'dispatch'
        if dispatch_dir.is_dir():
            for path in sorted(dispatch_dir.rglob('*.h')):
                if path.is_file():
                    found.add(path.relative_to(port_dir).as_posix())
    return found


def parse_manifest_units(raw: bytes, label: str) -> tuple[dict, set[str]]:
    try:
        record = json.loads(raw.decode('utf-8'))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise SystemExit(f'Invalid translation manifest JSON in {label}: {exc}') from exc
    if not isinstance(record, dict):
        raise SystemExit(f'Translation manifest {label} must be a JSON object')
    units: set[str] = set()
    for entry in record.get('units', []):
        if not isinstance(entry, dict) or not isinstance(entry.get('rust'), str):
            raise SystemExit(f'Malformed unit entry in {label}: {entry!r}')
        units.add(entry['rust'])
    return record, units


def collect_units_snapshot(snapshot: GitRefSnapshot | WorktreeSnapshot, manifests: set[str]) -> set[str]:
    units: set[str] = set()
    for rel in sorted(manifests):
        _, manifest_units = parse_manifest_units(snapshot.read_bytes(rel), f'{snapshot.label}:{rel}')
        units |= manifest_units
    return units


def collect_units_dir(port_dir: Path, manifests: set[str]) -> set[str]:
    units: set[str] = set()
    for rel in sorted(manifests):
        _, manifest_units = parse_manifest_units((port_dir / rel).read_bytes(), f'replayed:{rel}')
        units |= manifest_units
    return units


def parse_overlay_table(text: str, table: str, label: str) -> tuple[re.Match[str], set[str]]:
    pattern = re.compile(r'(my %' + re.escape(table) + r' = map \{ \$_ => 1 \} qw/\n)(.*?)(/;\n)', re.S)
    match = pattern.search(text)
    if not match:
        raise SystemExit(f'Could not locate %{table} table in {label}')
    return match, set(match.group(2).split())


def replace_overlay_table(text: str, table: str, names: set[str], label: str) -> str:
    match, _ = parse_overlay_table(text, table, label)
    body = ''.join(f'  {name}\n' for name in sorted(names))
    return text[:match.start(2)] + body + text[match.end(2):]


def linux_spec_base(spec: str, label: str) -> str:
    match = X86_SPEC_RE.fullmatch(spec)
    if not match:
        raise SystemExit(f'Invalid Linux RTCD overlay entry {spec!r} in {label}')
    return match.group(1)


def prepare_aom_dispatch_plan(
    base: GitRefSnapshot,
    head: GitRefSnapshot | WorktreeSnapshot,
    work_port: Path,
) -> dict[str, list[str] | None]:
    """Compare base vs head AOM RTCD overlays and stage overlay inputs for replay.

    Returns a mapping `platform -> list of CLI names to pass to enable_aom_dispatch.py`
    (an empty list means the overlay text/comments changed with no new functions, so
    enable_aom_dispatch.py still runs to refresh overlay_sha256; None means unchanged).
    """
    plan: dict[str, list[str] | None] = {'macos': None, 'linux': None}
    for platform, rel, table, is_linux in AOM_OVERLAYS:
        in_base = base.exists(rel)
        in_head = head.exists(rel)
        if not in_base and not in_head:
            continue
        if in_base != in_head:
            raise SystemExit(
                f'{rel}: AOM RTCD overlay was {"added" if in_head else "removed"} between base and head'
            )
        base_bytes = base.read_bytes(rel)
        head_bytes = head.read_bytes(rel)
        if base_bytes == head_bytes:
            continue
        base_text = base_bytes.decode('utf-8')
        head_text = head_bytes.decode('utf-8')
        _, base_names = parse_overlay_table(base_text, table, f'{base.label}:{rel}')
        _, head_names = parse_overlay_table(head_text, table, f'{head.label}:{rel}')
        removed = sorted(base_names - head_names)
        if removed:
            raise SystemExit(
                f'{rel}: removed RTCD entries cannot be replayed by tools/enable_aom_dispatch.py: '
                + ', '.join(removed)
            )
        added = sorted(head_names - base_names)
        # Keep head's surrounding overlay comments/structure, but seed the table
        # with base_names so enable_aom_dispatch.py performs the canonical table
        # insertion and dispatch rewrites for every added entry.
        staged = replace_overlay_table(head_text, table, base_names, f'{head.label}:{rel}')
        (work_port / rel).write_text(staged, encoding='utf-8')
        if is_linux:
            affected_bases = {linux_spec_base(spec, f'{head.label}:{rel}') for spec in added}
            cli_specs = sorted(
                spec
                for spec in head_names
                if linux_spec_base(spec, f'{head.label}:{rel}') in affected_bases
            )
            plan[platform] = cli_specs
        else:
            plan[platform] = added
    return plan


def run_tool(work_port: Path, tool_args: list[str], label: str) -> None:
    cmd = [sys.executable, '-I', *tool_args]
    proc = subprocess.run(cmd, cwd=work_port, capture_output=True, text=True)
    if proc.returncode != 0:
        details = []
        if proc.stdout.strip():
            details.append('stdout:\n' + proc.stdout.strip())
        if proc.stderr.strip():
            details.append('stderr:\n' + proc.stderr.strip())
        extra = '\n'.join(details)
        raise SystemExit(
            f'Replay tool {label} failed (exit {proc.returncode}): {" ".join(tool_args)}'
            + (f'\n{extra}' if extra else '')
        )


def format_unified_diff(rel: str, expected: bytes, actual: bytes) -> str:
    try:
        exp_lines = expected.decode('utf-8').splitlines()
        act_lines = actual.decode('utf-8').splitlines()
    except UnicodeDecodeError:
        return f'    binary mismatch: replayed sha256={sha256_hex(expected)}, head sha256={sha256_hex(actual)}'
    lines = list(
        difflib.unified_diff(
            exp_lines,
            act_lines,
            fromfile=f'replayed/{rel}',
            tofile=f'head/{rel}',
            lineterm='',
        )
    )
    if len(lines) > MAX_DIFF_LINES:
        lines = lines[:MAX_DIFF_LINES] + [f'... ({len(lines) - MAX_DIFF_LINES} more diff lines)']
    return '\n'.join(f'    {line}' for line in lines)


def describe_manifest_mismatch(rel: str, expected: bytes, actual: bytes) -> str:
    header = (
        f'manifest mismatch: {rel} '
        f'(replayed sha256={sha256_hex(expected)[:12]}, head sha256={sha256_hex(actual)[:12]})'
    )
    notes: list[str] = []
    try:
        exp_obj = json.loads(expected.decode('utf-8'))
        act_obj = json.loads(actual.decode('utf-8'))
    except (UnicodeDecodeError, json.JSONDecodeError):
        return header + '\n' + format_unified_diff(rel, expected, actual)

    if isinstance(exp_obj, dict) and isinstance(act_obj, dict):
        exp_units = {u['rust']: u for u in exp_obj.get('units', []) if isinstance(u, dict) and 'rust' in u}
        act_units = {u['rust']: u for u in act_obj.get('units', []) if isinstance(u, dict) and 'rust' in u}
        added = sorted(set(act_units) - set(exp_units))
        removed = sorted(set(exp_units) - set(act_units))
        if added:
            notes.append(f'    unexpected unit(s) added in head manifest: {", ".join(added)}')
        if removed:
            notes.append(f'    unit(s) removed in head manifest: {", ".join(removed)}')
        for rust_rel in sorted(set(exp_units) & set(act_units)):
            e_u, a_u = exp_units[rust_rel], act_units[rust_rel]
            for field in ('rust_sha256', 'production_rust_sha256'):
                if e_u.get(field) != a_u.get(field):
                    notes.append(
                        f'    {rust_rel}: {field} mismatch '
                        f'(replayed={e_u.get(field)}, head={a_u.get(field)})'
                    )
    diff = format_unified_diff(rel, expected, actual)
    if notes:
        return header + '\n' + '\n'.join(notes) + '\n' + diff
    return header + '\n' + diff


def verify_replay(
    port_root: Path,
    base_rev: str,
    head_rev: str | None = None,
    *,
    force_replay: bool = False,
    with_x86_c2r: bool = False,
) -> dict:
    repo_root, prefix = resolve_repo_and_prefix(port_root)
    base = GitRefSnapshot(repo_root, prefix, base_rev)
    head: GitRefSnapshot | WorktreeSnapshot = (
        GitRefSnapshot(repo_root, prefix, head_rev)
        if head_rev is not None
        else WorktreeSnapshot(repo_root, prefix)
    )

    base_manifests = discover_manifests_snapshot(base)
    head_manifests = discover_manifests_snapshot(head)
    base_units = collect_units_snapshot(base, base_manifests)
    head_units = collect_units_snapshot(head, head_manifests)
    base_headers = discover_dispatch_headers_snapshot(base)
    head_headers = discover_dispatch_headers_snapshot(head)

    guarded = base_manifests | head_manifests | base_units | head_units | base_headers | head_headers
    changed = changed_port_paths(repo_root, prefix, base, head)
    changed_guarded = sorted(changed & (guarded | CONFIG_TRIGGERS))

    if not force_replay and not changed_guarded:
        return {
            'status': 'fast_path',
            'base': base.commit,
            'head': head.label,
            'manifests': len(head_manifests),
            'units': len(head_units),
            'dispatch_headers': len(head_headers),
            'changed_guarded': [],
            'ran_tools': [],
            'mismatches': [],
        }

    mismatches: list[str] = []
    ran_tools: list[str] = []

    with tempfile.TemporaryDirectory(prefix='avif-owned-replay-') as tmp:
        work_port = base.materialize(Path(tmp))

        # Overlay head's committed writing tools and declarative dispatch config.
        # Never overlay translated sources, manifests, or generated dispatch headers.
        head.copy_tree_into('tools', work_port / 'tools')

        dav1d_dispatch = 'crates/dav1d/dispatch.txt'
        if head.exists(dav1d_dispatch):
            dest = work_port / dav1d_dispatch
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(head.read_bytes(dav1d_dispatch))
        elif (work_port / dav1d_dispatch).exists():
            (work_port / dav1d_dispatch).unlink()

        aom_dispatch_plan = prepare_aom_dispatch_plan(base, head, work_port)

        # 1. stable_rust
        if (work_port / 'tools/stable_rust.py').is_file():
            run_tool(work_port, ['tools/stable_rust.py'], 'stable_rust')
            ran_tools.append('stable_rust')

        # 2. optimize_aom_overheads
        if (work_port / 'tools/optimize_aom_overheads.py').is_file() and (
            work_port / 'crates/aom/TRANSLATION.json'
        ).is_file():
            run_tool(work_port, ['tools/optimize_aom_overheads.py'], 'optimize_aom_overheads')
            ran_tools.append('optimize_aom_overheads')

        # 3. aom_codec_features
        if (work_port / 'tools/aom_codec_features.py').is_file() and (
            work_port / 'translations/codec-registry.json'
        ).is_file():
            run_tool(work_port, ['tools/aom_codec_features.py'], 'aom_codec_features')
            ran_tools.append('aom_codec_features')

        # 4. enable_aom_dispatch (macOS Neon, then Linux x86)
        if (work_port / 'tools/enable_aom_dispatch.py').is_file() and (
            work_port / 'crates/aom/TRANSLATION.json'
        ).is_file():
            if aom_dispatch_plan['macos'] is not None:
                run_tool(
                    work_port,
                    ['tools/enable_aom_dispatch.py', *aom_dispatch_plan['macos']],
                    'enable_aom_dispatch (macos)',
                )
            if aom_dispatch_plan['linux'] is not None:
                run_tool(
                    work_port,
                    ['tools/enable_aom_dispatch.py', '--linux', *aom_dispatch_plan['linux']],
                    'enable_aom_dispatch (linux)',
                )
            ran_tools.append('enable_aom_dispatch')

        # 5. enable_dav1d_dispatch
        if (work_port / 'tools/enable_dav1d_dispatch.py').is_file() and (
            work_port / 'crates/dav1d/TRANSLATION.json'
        ).is_file():
            run_tool(work_port, ['tools/enable_dav1d_dispatch.py', '--apply'], 'enable_dav1d_dispatch')
            ran_tools.append('enable_dav1d_dispatch')

        # 6. prefix_c_abi_symbols
        if (work_port / 'tools/prefix_c_abi_symbols.py').is_file():
            run_tool(work_port, ['tools/prefix_c_abi_symbols.py'], 'prefix_c_abi_symbols')
            ran_tools.append('prefix_c_abi_symbols')

        # Optional 7. x86_c2r (regenerates printed crates/aom/src/simd/** from upstream/aom)
        if with_x86_c2r:
            target_dir = (
                head.port_root
                if isinstance(head, WorktreeSnapshot)
                else head.materialize(Path(tmp) / 'head-for-x86-c2r')
            )
            run_tool(target_dir, ['tools/x86_c2r/assemble.py', '--check'], 'x86_c2r')
            ran_tools.append('x86_c2r')

        # Compare manifests
        replayed_manifests = discover_manifests_dir(work_port)
        for rel in sorted(head_manifests - replayed_manifests):
            mismatches.append(f'unexpected manifest added without tool reproduction: {rel}')
        for rel in sorted(replayed_manifests - head_manifests):
            mismatches.append(f'manifest removed without tool reproduction: {rel}')
        for rel in sorted(replayed_manifests & head_manifests):
            expected = (work_port / rel).read_bytes()
            actual = head.read_bytes(rel)
            if actual != expected:
                mismatches.append(describe_manifest_mismatch(rel, expected, actual))

        # Compare every manifest-listed translated Rust unit byte for byte
        replayed_units = collect_units_dir(work_port, replayed_manifests)
        for rel in sorted(head_units - replayed_units):
            mismatches.append(f'translated unit listed in head manifest but not reproduced by replay: {rel}')
        for rel in sorted(replayed_units - head_units):
            mismatches.append(f'translated unit missing from head manifests after replay: {rel}')
        for rel in sorted(replayed_units | head_units):
            in_replayed = (work_port / rel).is_file()
            in_head = head.exists(rel)
            if not in_replayed and not in_head:
                mismatches.append(f'translated unit missing in both replay and head: {rel}')
                continue
            if not in_replayed:
                mismatches.append(f'translated unit exists in head but not produced by replay: {rel}')
                continue
            if not in_head:
                mismatches.append(f'translated unit missing in head: {rel}')
                continue
            expected = (work_port / rel).read_bytes()
            actual = head.read_bytes(rel)
            if actual != expected:
                mismatches.append(
                    f'translated unit mismatch: {rel} '
                    f'(replayed sha256={sha256_hex(expected)[:12]}, head sha256={sha256_hex(actual)[:12]})\n'
                    + format_unified_diff(rel, expected, actual)
                )

        # Compare AOM dispatch headers byte for byte
        replayed_headers = discover_dispatch_headers_dir(work_port)
        for rel in sorted(head_headers - replayed_headers):
            mismatches.append(f'unexpected dispatch header added without tool reproduction: {rel}')
        for rel in sorted(replayed_headers - head_headers):
            mismatches.append(f'dispatch header removed without tool reproduction: {rel}')
        for rel in sorted(replayed_headers & head_headers):
            expected = (work_port / rel).read_bytes()
            actual = head.read_bytes(rel)
            if actual != expected:
                mismatches.append(
                    f'dispatch header mismatch: {rel} '
                    f'(replayed sha256={sha256_hex(expected)[:12]}, head sha256={sha256_hex(actual)[:12]})\n'
                    + format_unified_diff(rel, expected, actual)
                )

        # Verify AOM RTCD overlays match the canonical form written by enable_aom_dispatch.py
        for _, rel, _, _ in AOM_OVERLAYS:
            if (work_port / rel).is_file() and head.exists(rel):
                expected = (work_port / rel).read_bytes()
                actual = head.read_bytes(rel)
                if actual != expected:
                    mismatches.append(
                        f'RTCD overlay mismatch (not in canonical tool output form): {rel}\n'
                        + format_unified_diff(rel, expected, actual)
                    )

    return {
        'status': 'failed' if mismatches else 'ok',
        'base': base.commit,
        'head': head.label,
        'manifests': len(replayed_manifests),
        'units': len(replayed_units),
        'dispatch_headers': len(replayed_headers),
        'changed_guarded': changed_guarded,
        'ran_tools': ran_tools,
        'mismatches': mismatches,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        '--base',
        required=True,
        help='Git commit or ref to replay owned translated sources from',
    )
    parser.add_argument(
        '--head',
        default=None,
        help='Git commit or ref to compare against (default: current working tree)',
    )
    parser.add_argument(
        '--force-replay',
        action='store_true',
        help='Run full replay even if no manifest or translated unit changed since --base',
    )
    parser.add_argument(
        '--with-x86-c2r',
        action='store_true',
        help='Also run tools/x86_c2r/assemble.py --check (requires pycparser, clang, rustfmt)',
    )
    parser.add_argument(
        '--port-root',
        type=Path,
        default=Path(__file__).resolve().parents[1],
        help='Path to the libavif-rs port directory (default: parent of tools/)',
    )
    parser.add_argument(
        '--json',
        type=Path,
        default=None,
        help='Write structured JSON report to this path',
    )
    args = parser.parse_args(argv)

    result = verify_replay(
        args.port_root,
        args.base,
        args.head,
        force_replay=args.force_replay,
        with_x86_c2r=args.with_x86_c2r,
    )

    if args.json is not None:
        args.json.parent.mkdir(parents=True, exist_ok=True)
        args.json.write_text(json.dumps(result, indent=2) + '\n', encoding='utf-8')

    base_short = result['base'][:12]
    if result['status'] == 'fast_path':
        print(
            f'owned-sources replay: fast path '
            f'(0 of {result["units"]} translated units and {result["manifests"]} manifests '
            f'changed since {base_short})'
        )
        return 0

    if result['status'] == 'ok':
        print(
            f'owned-sources replay OK: {result["units"]} translated units, '
            f'{result["manifests"]} manifests, and {result["dispatch_headers"]} dispatch headers '
            f'match byte for byte (base {base_short} -> {result["head"]}; '
            f'tools: {", ".join(result["ran_tools"])})'
        )
        return 0

    print(
        f'owned-sources replay FAILED ({len(result["mismatches"])} mismatch(es) '
        f'between {base_short} replay and {result["head"]}):',
        file=sys.stderr,
    )
    for item in result['mismatches']:
        print(item, file=sys.stderr)
    print(
        'Translated AVIF sources and manifests are owned code (libavif-rs ADR 0059) '
        'and may change only through committed, re-runnable tools '
        f'({", ".join(DECLARED_TOOL_ORDER)}), never by hand.',
        file=sys.stderr,
    )
    return 1


if __name__ == '__main__':
    raise SystemExit(main())
