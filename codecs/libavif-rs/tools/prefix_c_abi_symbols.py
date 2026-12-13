#!/usr/bin/env python3
"""Prefix exported C ABI symbols unless the non-default `c-abi` feature is enabled.

Usage:
    python3 -I tools/prefix_c_abi_symbols.py            apply rewrites and refresh manifests
    python3 -I tools/prefix_c_abi_symbols.py --check    fail if any source or manifest differs

Issue #497 / libavif-rs ADR 0059:
By default (`not(feature = "c-abi")`), the four published AVIF port crates
(`ferrisma-libavif`, `ferrisma-libaom`, `ferrisma-dav1d`, `ferrisma-libavif-sharpyuv`)
export all internal C symbols with a `ferrisma_` prefix via `export_name` and bind
internal `extern "C"` / `extern "C-unwind"` declarations via `link_name`, preventing
duplicate-symbol link errors or silent interposition when a downstream binary also
links C `libavif`, `libaom`, `libdav1d`, or `libsharpyuv`.

When the non-default `c-abi` feature is enabled (used exclusively by C oracle
harnesses, fuzzers, sanitizers, and ABI/linkage tests), the original unprefixed
C ABI symbol names are exported via `no_mangle`.

System and optional external library symbols (`libc`, `libm`, `pthread`, `libyuv`,
`rav1e`, `svt`, `libgav1`, `avm`) are never in the port's defined symbol set and
are left untouched.

This tool is deterministic and idempotent: running it on its own output makes
zero changes, and `tools/check_owned_sources_replay.py` replays it from `--base`
as part of the owned-sources replay gate.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PREFIX = 'ferrisma_'
PRODUCTION_SPLIT = '\n#[cfg(feature = "port-test-bridges")]'

# Lexer for skipping Rust string/byte-string/char literals and comments.
TOKEN_SKIP_RE = re.compile(
    r"//[^\n]*|/\*.*?\*/|b?r(#*)\".*?\"\1|b?\"(?:\\.|[^\"\\])*\"|b?'(?:\\.|[^'\\])'",
    re.S,
)

# Match a concrete or macro item name following attributes.
ITEM_HEAD_RE = re.compile(
    r'^\s*(?:(?:#\[[^\]]*\]|//[^\n]*|/\*.*?\*/)\s*)*'
    r'(?:pub(?:\([^)]*\))?\s+)?(?:unsafe\s+)?(?:extern\s+"[^"]+"\s+)?'
    r'(?:fn|static(?:\s+mut)?)\s+(\$?[A-Za-z_][A-Za-z0-9_]*)\b',
    re.S,
)

# Match `#[no_mangle]` or `#[cfg_attr(<cond>, no_mangle)]` on its own line.
NO_MANGLE_LINE_RE = re.compile(
    r'^(?P<indent>[ \t]*)#\[(?P<inner>no_mangle|cfg_attr\((?P<cond>.+?),\s*no_mangle\))\](?P<trail>[ \t]*)$',
    re.M,
)

# Match an already-prefixed `export_name` attribute (single-line or rustfmt-wrapped).
ALREADY_EXPORT_NAME_RE = re.compile(
    r'^\s*#\[cfg_attr\(\s*(?:all\([^)]*not\(feature = "c-abi"\)[^)]*\)|not\(feature = "c-abi"\)),\s*'
    r'export_name\s*=\s*(?:"ferrisma_(?P<sym>[A-Za-z_][A-Za-z0-9_]*)"|concat!\("ferrisma_",\s*stringify!\(\$(?P<mvar>[A-Za-z_][A-Za-z0-9_]*)\)\))\s*,?\s*\)\]',
    re.S,
)

# Match an `extern "C"` or `extern "C-unwind"` block header.
EXTERN_BLOCK_RE = re.compile(r'\b(?:unsafe\s+)?extern\s+"C(?:-unwind)?"\s*\{')

# Match a foreign item declaration inside an extern block.
FOREIGN_ITEM_RE = re.compile(
    r'(?P<indent>[ \t]*)(?P<item>(?:pub(?:\([^)]*\))?\s+)?(?:fn|static(?:\s+mut)?)\s+(?P<name>\$?[A-Za-z_][A-Za-z0-9_]*)\b)',
)

# Match an already-present `link_name` attribute targeting our `ferrisma_` prefix.
ALREADY_LINK_NAME_RE = re.compile(
    r'#\[cfg_attr\(\s*not\(feature = "c-abi"\),\s*link_name\s*=\s*(?:"ferrisma_(?P<sym>[A-Za-z_][A-Za-z0-9_]*)"|concat!\("ferrisma_",\s*stringify!\(\$(?P<mvar>[A-Za-z_][A-Za-z0-9_]*)\)\))\s*,?\s*\)\]',
    re.S,
)


def manifests(port_root: Path) -> list[Path]:
    found: list[Path] = []
    root_manifest = port_root / 'TRANSLATION.json'
    if root_manifest.is_file():
        found.append(root_manifest)
    translations_dir = port_root / 'translations'
    if translations_dir.is_dir():
        found.extend(sorted(p for p in translations_dir.glob('*.json') if p.is_file()))
    crates_dir = port_root / 'crates'
    if crates_dir.is_dir():
        found.extend(sorted(p for p in crates_dir.glob('*/TRANSLATION*.json') if p.is_file()))
    return found


def is_excluded_rel(rel: str) -> bool:
    return rel.startswith(('upstream/', 'target/', 'build/', 'tools/'))


def is_test_or_example_rel(rel: str) -> bool:
    parts = rel.split('/')
    return (
        parts[0] in ('tests', 'examples')
        or (len(parts) >= 3 and parts[0] == 'crates' and parts[2] in ('tests', 'examples'))
    )


def library_rs_files(port_root: Path) -> list[Path]:
    files = []
    for path in sorted(port_root.rglob('*.rs')):
        rel = path.relative_to(port_root).as_posix()
        if is_excluded_rel(rel) or is_test_or_example_rel(rel):
            continue
        files.append(path)
    return files


def all_rs_files(port_root: Path) -> list[Path]:
    files = []
    for path in sorted(port_root.rglob('*.rs')):
        rel = path.relative_to(port_root).as_posix()
        if is_excluded_rel(rel):
            continue
        files.append(path)
    return files


def skip_ranges(text: str) -> list[tuple[int, int]]:
    """Return sorted non-overlapping (start, end) ranges of comments and literals."""
    return [(m.start(), m.end()) for m in TOKEN_SKIP_RE.finditer(text)]


def inside_ranges(pos: int, ranges: list[tuple[int, int]]) -> bool:
    lo, hi = 0, len(ranges)
    while lo < hi:
        mid = (lo + hi) // 2
        start, end = ranges[mid]
        if pos < start:
            hi = mid
        elif pos >= end:
            lo = mid + 1
        else:
            return True
    return False


def find_matching_delim(text: str, open_pos: int, open_ch: str, close_ch: str, ranges: list[tuple[int, int]]) -> int:
    """Return the index of the matching closing delimiter, skipping strings/comments."""
    depth = 0
    pos = open_pos
    n = len(text)
    r_idx = 0
    r_len = len(ranges)
    while r_idx < r_len and ranges[r_idx][1] <= pos:
        r_idx += 1
    while pos < n:
        if r_idx < r_len and pos == ranges[r_idx][0]:
            pos = ranges[r_idx][1]
            r_idx += 1
            continue
        ch = text[pos]
        if ch == open_ch:
            depth += 1
        elif ch == close_ch:
            depth -= 1
            if depth == 0:
                return pos
        pos += 1
    raise SystemExit(f'Unterminated {open_ch!r} at offset {open_pos}')


def split_top_level_args(text: str, ranges_offset: int, ranges: list[tuple[int, int]]) -> list[str]:
    """Split a macro argument list on top-level commas."""
    parts: list[str] = []
    depth = 0
    start = 0
    for i, ch in enumerate(text):
        if inside_ranges(ranges_offset + i, ranges):
            continue
        if ch in '([{':
            depth += 1
        elif ch in ')]}':
            depth -= 1
        elif ch == ',' and depth == 0:
            parts.append(text[start:i].strip())
            start = i + 1
    tail = text[start:].strip()
    if tail:
        parts.append(tail)
    return parts


def collect_macro_defined_symbols(text: str, ranges: list[tuple[int, int]]) -> set[str]:
    """Collect symbol names generated by `macro_rules!` blocks that emit exported fns."""
    if 'macro_rules!' not in text or 'no_mangle' not in text:
        return set()

    # Map macro_name -> (exported_positional_indices, exported_bracket_indices, bridge_arrow_mode, arm_body)
    macros: dict[str, dict] = {}
    macro_spans: list[tuple[int, int]] = []

    for m in re.finditer(r'\bmacro_rules!\s+([A-Za-z_][A-Za-z0-9_]*)\s*\{', text):
        if inside_ranges(m.start(), ranges):
            continue
        mname = m.group(1)
        brace_open = m.end() - 1
        brace_close = find_matching_delim(text, brace_open, '{', '}', ranges)
        macro_spans.append((m.start(), brace_close + 1))
        body = text[brace_open + 1:brace_close]

        # Extract the macro arm pattern (the balanced `(...)` before `=>`).
        pat_open_idx = body.find('(')
        if pat_open_idx < 0:
            continue
        pat_open_abs = brace_open + 1 + pat_open_idx
        pat_close_abs = find_matching_delim(text, pat_open_abs, '(', ')', ranges)
        pat = text[pat_open_abs:pat_close_abs + 1]
        after_pat = text[pat_close_abs + 1:brace_close]
        arrow = after_pat.find('=>')
        if arrow < 0:
            continue
        tmpl = after_pat[arrow + 2:]

        # Find exported `$var` names directly emitted inside this macro template.
        direct_vars: set[str] = set()
        for nm in NO_MANGLE_LINE_RE.finditer(tmpl):
            after = tmpl[nm.end():]
            am = ALREADY_EXPORT_NAME_RE.match(after)
            if am:
                after = after[am.end():]
            im = ITEM_HEAD_RE.match(after)
            if im and im.group(1).startswith('$'):
                direct_vars.add(im.group(1)[1:])

        # Record positional parameters and bracketed ident lists from `pat`.
        # Strip outer `(...)` or `{...}`.
        if pat and pat[0] in '({' and pat[-1] in ')}':
            inner_pat = pat[1:-1].strip()
        else:
            inner_pat = pat

        bridge_mode = '=>' in inner_pat and '$(' in inner_pat
        pos_params: dict[str, int] = {}
        bracket_params: dict[str, int] = {}
        if not bridge_mode:
            # Split top-level comma-separated parameters in `inner_pat`.
            pat_args: list[str] = []
            depth = 0
            s = 0
            for idx, ch in enumerate(inner_pat):
                if ch in '([{':
                    depth += 1
                elif ch in ')]}':
                    depth -= 1
                elif ch == ',' and depth == 0:
                    pat_args.append(inner_pat[s:idx].strip())
                    s = idx + 1
            if inner_pat[s:].strip():
                pat_args.append(inner_pat[s:].strip())
            for arg_idx, arg in enumerate(pat_args):
                if arg.startswith('[') and arg.endswith(']'):
                    for pm in re.finditer(r'\$([A-Za-z_][A-Za-z0-9_]*)\s*:\s*ident', arg):
                        bracket_params[pm.group(1)] = arg_idx
                else:
                    pm = re.match(r'\$([A-Za-z_][A-Za-z0-9_]*)\s*:\s*ident\b', arg)
                    if pm:
                        pos_params[pm.group(1)] = arg_idx

        macros[mname] = {
            'direct_vars': direct_vars,
            'pos_params': pos_params,
            'bracket_params': bracket_params,
            'bridge_mode': bridge_mode,
            'tmpl': tmpl,
        }

    # Propagate exports from helper macros invoked inside outer macros
    # (e.g. `cfl_subsample_functions!` invoking `cfl_subsample!($n4x4, ...)`).
    changed = True
    while changed:
        changed = False
        for mname, info in macros.items():
            tmpl = info['tmpl']
            for other, oinfo in macros.items():
                if other == mname or not oinfo['direct_vars'] or oinfo['bridge_mode']:
                    continue
                other_pos = {oinfo['pos_params'][v] for v in oinfo['direct_vars'] if v in oinfo['pos_params']}
                if not other_pos:
                    continue
                for call in re.finditer(r'\b' + re.escape(other) + r'!\s*\(', tmpl):
                    # Extract top-level arguments of the nested macro invocation.
                    depth = 1
                    k = call.end()
                    start = k
                    args: list[str] = []
                    while k < len(tmpl) and depth > 0:
                        ch = tmpl[k]
                        if ch in '([{':
                            depth += 1
                        elif ch in ')]}':
                            depth -= 1
                            if depth == 0:
                                args.append(tmpl[start:k].strip())
                                break
                        elif ch == ',' and depth == 1:
                            args.append(tmpl[start:k].strip())
                            start = k + 1
                        k += 1
                    for idx in other_pos:
                        if idx < len(args) and args[idx].startswith('$'):
                            var = args[idx][1:]
                            if var not in info['direct_vars']:
                                info['direct_vars'].add(var)
                                changed = True

    symbols: set[str] = set()
    for mname, info in macros.items():
        if not info['direct_vars']:
            continue
        for inv in re.finditer(r'\b' + re.escape(mname) + r'!\s*([({])', text):
            if inside_ranges(inv.start(), ranges):
                continue
            if any(ms <= inv.start() < me for ms, me in macro_spans):
                continue
            open_ch = inv.group(1)
            close_ch = ')' if open_ch == '(' else '}'
            open_pos = inv.end() - 1
            close_pos = find_matching_delim(text, open_pos, open_ch, close_ch, ranges)
            arg_text = text[open_pos + 1:close_pos]
            if info['bridge_mode']:
                for bm in re.finditer(r'\b([A-Za-z_][A-Za-z0-9_]*)\s*=>', arg_text):
                    if not inside_ranges(open_pos + 1 + bm.start(), ranges):
                        symbols.add(bm.group(1))
                continue
            args = split_top_level_args(arg_text, open_pos + 1, ranges)
            pos_indices = {info['pos_params'][v] for v in info['direct_vars'] if v in info['pos_params']}
            bracket_indices = {info['bracket_params'][v] for v in info['direct_vars'] if v in info['bracket_params']}
            for idx in pos_indices:
                if idx < len(args) and re.fullmatch(r'[A-Za-z_][A-Za-z0-9_]*', args[idx]):
                    symbols.add(args[idx])
            for idx in bracket_indices:
                if idx < len(args) and args[idx].startswith('[') and args[idx].endswith(']'):
                    for ident in re.findall(r'\b([A-Za-z_][A-Za-z0-9_]*)\b', args[idx][1:-1]):
                        symbols.add(ident)
    return symbols


def collect_defined_symbols_in_text(text: str) -> set[str]:
    """Collect all defined C ABI symbols in a single Rust source file."""
    if 'no_mangle' not in text:
        return set()
    ranges = skip_ranges(text)
    symbols: set[str] = set()
    for m in NO_MANGLE_LINE_RE.finditer(text):
        if inside_ranges(m.start(), ranges):
            continue
        after = text[m.end():]
        am = ALREADY_EXPORT_NAME_RE.match(after)
        if am:
            if am.group('sym'):
                symbols.add(am.group('sym'))
                continue
            after = after[am.end():]
        im = ITEM_HEAD_RE.match(after)
        if im and not im.group(1).startswith('$'):
            symbols.add(im.group(1))
    symbols |= collect_macro_defined_symbols(text, ranges)
    return symbols


def collect_defined_symbols(port_root: Path) -> set[str]:
    """Collect the exact set of all C ABI symbols defined across the AVIF port crates."""
    defined: set[str] = set()
    for path in library_rs_files(port_root):
        defined |= collect_defined_symbols_in_text(path.read_text(encoding='utf-8'))
    return defined


def rewrite_definitions(text: str, rel: str, counts: dict[str, int]) -> str:
    """Rewrite `#[no_mangle]` and `#[cfg_attr(<cond>, no_mangle)]` definitions."""
    if 'no_mangle' not in text:
        return text
    ranges = skip_ranges(text)
    pieces: list[str] = []
    last = 0

    for m in NO_MANGLE_LINE_RE.finditer(text):
        if inside_ranges(m.start(), ranges):
            continue
        indent = m.group('indent')
        inner = m.group('inner')
        cond = m.group('cond')
        after = text[m.end():]

        # Already guarded by `feature = "c-abi"`.
        if cond is not None and 'feature = "c-abi"' in cond:
            if not ALREADY_EXPORT_NAME_RE.match(after):
                raise SystemExit(
                    f'{rel}: `#[{inner}]` is not followed by a matching `export_name = "{PREFIX}..."` attribute'
                )
            continue

        im = ITEM_HEAD_RE.match(after)
        if not im:
            raise SystemExit(
                f'{rel}: could not find item name after `#[{inner}]` near: {after[:120]!r}'
            )
        name = im.group(1)

        if name.startswith('$'):
            if cond is not None:
                raise SystemExit(f'{rel}: unexpected conditional macro no_mangle: #[{inner}] on {name}')
            replacement = (
                f'{indent}#[cfg_attr(feature = "c-abi", no_mangle)]\n'
                f'{indent}#[cfg_attr(not(feature = "c-abi"), export_name = concat!("{PREFIX}", stringify!({name})))]'
            )
            counts['macro-defs'] = counts.get('macro-defs', 0) + 1
        elif cond is None:
            replacement = (
                f'{indent}#[cfg_attr(feature = "c-abi", no_mangle)]\n'
                f'{indent}#[cfg_attr(not(feature = "c-abi"), export_name = "{PREFIX}{name}")]'
            )
            counts['defs'] = counts.get('defs', 0) + 1
        else:
            cond_clean = cond.strip()
            replacement = (
                f'{indent}#[cfg_attr(all({cond_clean}, feature = "c-abi"), no_mangle)]\n'
                f'{indent}#[cfg_attr(all({cond_clean}, not(feature = "c-abi")), export_name = "{PREFIX}{name}")]'
            )
            counts['cond-defs'] = counts.get('cond-defs', 0) + 1

        pieces.append(text[last:m.start()])
        pieces.append(replacement)
        last = m.end()

    if not pieces:
        return text
    pieces.append(text[last:])
    return ''.join(pieces)


def rewrite_extern_block_body(
    body: str,
    body_offset: int,
    ranges: list[tuple[int, int]],
    defined_symbols: set[str],
    counts: dict[str, int],
) -> str:
    """Add `#[cfg_attr(not(feature = "c-abi"), link_name = "ferrisma_<sym>")]` inside an extern block."""
    # Walk statements inside the extern block. Each statement ends with `;` at
    # delimiter depth 0 (outside strings/comments), or is wrapped in `$( ... )*`.
    out: list[str] = []
    pos = 0
    n = len(body)

    while pos < n:
        # Advance to the next `fn` or `static` declaration in this extern block.
        m = FOREIGN_ITEM_RE.search(body, pos)
        if not m:
            out.append(body[pos:])
            break
        item_start = m.start('item')
        if inside_ranges(body_offset + item_start, ranges):
            out.append(body[pos:m.end()])
            pos = m.end()
            continue

        # Ensure `item_start` is at the beginning of a foreign item (only whitespace,
        # `$(` macro opener, attributes, comments, or `;` since `pos`).
        # Find the preceding boundary (previous `;`, `$(`, or start of `body`).
        prefix_slice = body[pos:item_start]
        # Skip if `fn` is part of a function-pointer type inside a previous signature
        # (e.g. `Option<unsafe extern "C" fn(...)>`). Check delimiter balance from `pos`,
        # ignoring macro repetition markers `$(` and `)*` / `)+` / `)?`.
        depth = 0
        idx = 0
        plen = len(prefix_slice)
        while idx < plen:
            if inside_ranges(body_offset + pos + idx, ranges):
                idx += 1
                continue
            ch = prefix_slice[idx]
            if ch == '$' and idx + 1 < plen and prefix_slice[idx + 1] == '(':
                idx += 2
                continue
            if ch == ')' and idx + 1 < plen and prefix_slice[idx + 1] in '*+?':
                idx += 2
                continue
            if ch in '([<':
                depth += 1
            elif ch in ')]>' and (idx == 0 or prefix_slice[idx - 1] != '-'):
                depth -= 1
            idx += 1
        if depth != 0:
            # Inside parameter/return type of another item; advance past `m.end()`.
            out.append(body[pos:m.end()])
            pos = m.end()
            continue

        # Also skip `unsafe extern "C" fn(` inside a type alias or pointer type (unlikely at depth 0,
        # but guard against `extern "C" fn` right before `fn`).
        before_stripped = prefix_slice.rstrip()
        if before_stripped.endswith(('"C"', '"C-unwind"', 'unsafe')):
            out.append(body[pos:m.end()])
            pos = m.end()
            continue

        name = m.group('name')
        is_macro_var = name.startswith('$')
        if not is_macro_var and name not in defined_symbols:
            # External symbol (libc, libm, pthread, optional third-party codec): leave untouched.
            # Advance to the end of this declaration (`;`) so we skip its parameter list.
            semi = find_statement_semicolon(body, m.end(), body_offset, ranges)
            out.append(body[pos:semi])
            pos = semi
            continue

        # Look at the attributes immediately preceding this item (after the previous `;` or `$(`).
        attr_window_start = max(
            prefix_slice.rfind(';'),
            prefix_slice.rfind('$('),
        )
        attr_window = prefix_slice[attr_window_start + 1:] if attr_window_start >= 0 else prefix_slice
        if ALREADY_LINK_NAME_RE.search(attr_window):
            semi = find_statement_semicolon(body, m.end(), body_offset, ranges)
            out.append(body[pos:semi])
            pos = semi
            continue

        # Determine indentation for the inserted attribute.
        line_start = body.rfind('\n', pos, item_start)
        if line_start >= 0:
            line_prefix = body[line_start + 1:item_start]
            if line_prefix.strip() == '':
                attr_indent = line_prefix
                insert_at = item_start
                if is_macro_var:
                    attr = (
                        f'#[cfg_attr(not(feature = "c-abi"), link_name = concat!("{PREFIX}", stringify!({name})))]\n'
                        f'{attr_indent}'
                    )
                    counts['macro-externs'] = counts.get('macro-externs', 0) + 1
                else:
                    attr = (
                        f'#[cfg_attr(not(feature = "c-abi"), link_name = "{PREFIX}{name}")]\n'
                        f'{attr_indent}'
                    )
                    counts['externs'] = counts.get('externs', 0) + 1
            else:
                # Inline macro form like `$(fn $name(...);)*`.
                insert_at = item_start
                if is_macro_var:
                    attr = f'#[cfg_attr(not(feature = "c-abi"), link_name = concat!("{PREFIX}", stringify!({name})))] '
                    counts['macro-externs'] = counts.get('macro-externs', 0) + 1
                else:
                    attr = f'#[cfg_attr(not(feature = "c-abi"), link_name = "{PREFIX}{name}")] '
                    counts['externs'] = counts.get('externs', 0) + 1
        else:
            insert_at = item_start
            if is_macro_var:
                attr = f'#[cfg_attr(not(feature = "c-abi"), link_name = concat!("{PREFIX}", stringify!({name})))] '
                counts['macro-externs'] = counts.get('macro-externs', 0) + 1
            else:
                attr = f'#[cfg_attr(not(feature = "c-abi"), link_name = "{PREFIX}{name}")] '
                counts['externs'] = counts.get('externs', 0) + 1

        semi = find_statement_semicolon(body, m.end(), body_offset, ranges)
        out.append(body[pos:insert_at])
        out.append(attr)
        out.append(body[insert_at:semi])
        pos = semi

    return ''.join(out)


def find_statement_semicolon(body: str, start: int, body_offset: int, ranges: list[tuple[int, int]]) -> int:
    """Return the index right after the terminating `;` of a foreign declaration."""
    depth = 0
    pos = start
    n = len(body)
    while pos < n:
        if inside_ranges(body_offset + pos, ranges):
            pos += 1
            continue
        ch = body[pos]
        if ch in '([<':
            depth += 1
        elif ch in ')]>' and (pos == 0 or body[pos - 1] != '-'):
            depth -= 1
        elif ch == ';' and depth == 0:
            return pos + 1
        pos += 1
    return n


def rewrite_externs(text: str, defined_symbols: set[str], counts: dict[str, int]) -> str:
    """Add conditional `link_name` attributes to internal declarations in `extern "C"` blocks."""
    if 'extern "C' not in text:
        return text
    ranges = skip_ranges(text)
    pieces: list[str] = []
    last = 0
    pos = 0
    while True:
        m = EXTERN_BLOCK_RE.search(text, pos)
        if not m:
            break
        if inside_ranges(m.start(), ranges):
            pos = m.end()
            continue
        brace_open = m.end() - 1
        brace_close = find_matching_delim(text, brace_open, '{', '}', ranges)
        body = text[brace_open + 1:brace_close]
        new_body = rewrite_extern_block_body(body, brace_open + 1, ranges, defined_symbols, counts)
        if new_body != body:
            pieces.append(text[last:brace_open + 1])
            pieces.append(new_body)
            last = brace_close
        pos = brace_close + 1

    if not pieces:
        return text
    pieces.append(text[last:])
    return ''.join(pieces)


def rewrite_text(text: str, rel: str, defined_symbols: set[str], counts: dict[str, int]) -> str:
    text = rewrite_definitions(text, rel, counts)
    text = rewrite_externs(text, defined_symbols, counts)
    return text


def digests(text: str) -> tuple[str, str]:
    production = text.split(PRODUCTION_SPLIT, 1)[0]
    return (
        hashlib.sha256(text.encode('utf-8')).hexdigest(),
        hashlib.sha256(production.encode('utf-8')).hexdigest(),
    )


def run(port_root: Path, *, check: bool = False) -> dict:
    defined_symbols = collect_defined_symbols(port_root)
    files = all_rs_files(port_root)

    changed: list[str] = []
    outputs: dict[Path, str] = {}
    counts: dict[str, int] = {}

    for path in files:
        rel = path.relative_to(port_root).as_posix()
        text = path.read_text(encoding='utf-8')
        new = rewrite_text(text, rel, defined_symbols, counts)
        if new != text:
            changed.append(rel)
            outputs[path] = new

    if not check:
        for path, new in outputs.items():
            path.write_text(new, encoding='utf-8')

    manifest_paths = manifests(port_root)
    stale: list[tuple[str, str]] = []
    updated_manifests: list[str] = []

    for mpath in manifest_paths:
        record = json.loads(mpath.read_text(encoding='utf-8'))
        dirty = False
        for unit in record.get('units', []):
            unit_path = port_root / unit['rust']
            unit_text = outputs.get(unit_path) if check else unit_path.read_text(encoding='utf-8')
            if unit_text is None:
                unit_text = unit_path.read_text(encoding='utf-8')
            full, production = digests(unit_text)
            if unit['rust_sha256'] != full or (
                'production_rust_sha256' in unit and unit['production_rust_sha256'] != production
            ):
                stale.append((mpath.relative_to(port_root).as_posix(), unit['rust']))
                if not check:
                    unit['rust_sha256'] = full
                    if 'production_rust_sha256' in unit:
                        unit['production_rust_sha256'] = production
                    dirty = True
        if dirty:
            mpath.write_text(json.dumps(record, indent=2) + '\n', encoding='utf-8')
            updated_manifests.append(mpath.relative_to(port_root).as_posix())

    return {
        'defined_symbols': len(defined_symbols),
        'scanned_files': len(files),
        'changed_files': changed,
        'stale_digests': stale,
        'updated_manifests': updated_manifests,
        'counts': counts,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        '--check',
        action='store_true',
        help='Verify all sources and manifests match the prefixed C ABI output without writing',
    )
    parser.add_argument(
        '--port-root',
        type=Path,
        default=ROOT,
        help='Path to the libavif-rs port directory (default: parent of tools/)',
    )
    args = parser.parse_args(argv)

    result = run(args.port_root.resolve(), check=args.check)

    if args.check:
        if result['changed_files'] or result['stale_digests']:
            for rel in result['changed_files']:
                print(f'not rewritten: {rel}', file=sys.stderr)
            for manifest_rel, unit_rel in result['stale_digests']:
                print(f'stale digest: {manifest_rel}: {unit_rel}', file=sys.stderr)
            raise SystemExit('the tree differs from the output of tools/prefix_c_abi_symbols.py')
        print(
            f'C ABI symbol isolation up to date across {result["scanned_files"]} files '
            f'({result["defined_symbols"]} isolated symbols)'
        )
        return 0

    print(
        f'Prefixed C ABI symbols in {len(result["changed_files"])} of {result["scanned_files"]} files '
        f'({result["defined_symbols"]} isolated symbols, {len(result["updated_manifests"])} manifests updated; '
        f'rewrites={result["counts"]})'
    )
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
