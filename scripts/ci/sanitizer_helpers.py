"""Shared helpers for the codec sanitizer runners (issue #550).

Used by `codecs/libjxl-rs/tools/run_sanitizers.py` and
`codecs/libavif-rs/tools/run_sanitizers.py` so CSV expansion, cargo test count
parsing, workspace path containment, host target detection, RUSTFLAGS mapping,
and Linux invocation formatting live in one place.
"""
from __future__ import annotations

from pathlib import Path
import platform
import re
import shlex
from typing import Iterable

TEST_RESULT_PATTERN = re.compile(
    r"test result:\s+\w+\.\s+(\d+)\s+passed;\s+(\d+)\s+failed;\s+(\d+)\s+ignored;"
)


def detect_host_target(
    supported_hosts: dict[tuple[str, str], tuple[str, str]],
    requirement: str,
    *,
    system: str | None = None,
    machine: str | None = None,
) -> tuple[str, str]:
    host_system = platform.system() if system is None else system
    host_machine = platform.machine() if machine is None else machine
    match = supported_hosts.get((host_system, host_machine))
    if match is not None:
        return match
    raise ValueError(f"Unsupported native host {host_system}/{host_machine}; {requirement}")


def expand_csv_items(
    raw_items: list[str] | None,
    allowed: tuple[str, ...],
    label: str,
    *,
    case_insensitive: bool = True,
) -> list[str]:
    if not raw_items:
        return list(allowed)
    parsed: list[str] = []
    for raw in raw_items:
        for part in raw.split(","):
            token = part.strip()
            if case_insensitive:
                token = token.lower()
            if not token:
                continue
            if token.lower() == "all":
                parsed.extend(allowed)
            elif token in allowed:
                parsed.append(token)
            else:
                raise ValueError(
                    f"Unknown {label} {token!r}; expected one of: {', '.join((*allowed, 'all'))}"
                )
    deduped = list(dict.fromkeys(parsed))
    if not deduped:
        raise ValueError(f"No {label} selected")
    return deduped


def build_rustflags(sanitizer: str) -> list[str]:
    if sanitizer == "address":
        return ["-Zsanitizer=address", "-Cforce-frame-pointers=yes"]
    if sanitizer == "leak":
        return ["-Zsanitizer=leak", "-Cforce-frame-pointers=yes"]
    if sanitizer == "thread":
        return ["-Zsanitizer=thread", "-Cforce-frame-pointers=yes"]
    if sanitizer == "memory":
        return [
            "-Zsanitizer=memory",
            "-Zsanitizer-memory-track-origins=2",
            "-Cforce-frame-pointers=yes",
            "-Cdebuginfo=1",
        ]
    if sanitizer == "undefined":
        return ["-Zub-checks=yes", "-Cforce-frame-pointers=yes"]
    if sanitizer == "miri":
        return []
    raise ValueError(f"Unsupported sanitizer: {sanitizer}")


def parse_cargo_test_counts(output: str) -> dict[str, int]:
    """Sum `test result: ... X passed; Y failed; Z ignored` lines from cargo test output."""
    totals = {"passed": 0, "failed": 0, "ignored": 0}
    for match in TEST_RESULT_PATTERN.finditer(output):
        totals["passed"] += int(match.group(1))
        totals["failed"] += int(match.group(2))
        totals["ignored"] += int(match.group(3))
    return totals


def ensure_within_workspace(path: Path, workspace_root: Path) -> Path:
    resolved = path.resolve()
    root_resolved = workspace_root.resolve()
    try:
        resolved.relative_to(root_resolved)
    except ValueError as exc:
        raise ValueError(
            f"Path must stay inside repository checkout ({root_resolved}): {resolved}"
        ) from exc
    return resolved


def format_linux_invocation(
    script_relpath: str,
    sanitizer: str,
    *,
    profile: str = "release",
    mode: str = "smoke",
    before_profile: Iterable[str] = (),
    trailing_args: Iterable[str] = (),
) -> str:
    return shlex.join(
        [
            "python3",
            script_relpath,
            "--sanitizer",
            sanitizer,
            *before_profile,
            "--profile",
            profile,
            "--mode",
            mode,
            *trailing_args,
        ]
    )
