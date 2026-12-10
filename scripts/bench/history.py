#!/usr/bin/env python3
"""Benchmark history store and noise-calibrated regression gate for Ferrisma.

Supports three native hardware classes:
  - macos-arm64          (Apple Silicon, e.g. macos-26)
  - linux-arm64-neoverse (Arm Neoverse / Linux AArch64, e.g. ubuntu-24.04-arm)
  - linux-x86_64         (x86-64 Linux, e.g. ubuntu-24.04)

Design invariants (issue #62, ADR-0041 section 6, ADR-0007):
  1. Runtime ISA & host capabilities are detected directly from /proc/cpuinfo
     (Linux) or sysctl (macOS). AVX-512 and other optional extensions are
     NEVER inferred from a runner label, OS name, or CPU marketing name.
  2. Evidence is source-bound: every run records commit SHA, Rust toolchain,
     CLI binary SHA-256, input/output SHA-256 hashes, raw per-repetition
     samples, and host ISA metadata.
  3. Unavailable hardware classes, unsupported codecs (for example AVIF on
     Linux ARM64 under ADR-0026), or missing fixtures are labeled explicitly
     as `unavailable` or `dev_machine_only` rather than omitted or faked.
  4. Regression detection uses a noise-calibrated threshold over rolling
     history grouped strictly by (hardware_class, cpu_model, workload_id):
         effective_threshold_pct = max(min_threshold_pct, noise_multiplier * noise_floor_pct)
     where noise_floor_pct is derived from robust dispersion (max of MAD sigma
     and IQR sigma) relative to the baseline median. Paired base-vs-head
     comparisons (`--paired`) are also supported.
  5. Gate mode defaults to `report` (ADR-0041 section 6: performance is
     reported, not gated by default until hosted noise floors are calibrated).
     Pass `--gate-mode enforce` to fail with exit code 1 on calibrated
     regressions.
"""

from __future__ import annotations

import argparse
from datetime import datetime, timezone
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from typing import Any, Mapping, Optional, Sequence

SCHEMA_VERSION = 1

HARDWARE_CLASSES = (
    "macos-arm64",
    "linux-arm64-neoverse",
    "linux-x86_64",
)

SIZE_CLASSES = ("1mp", "12mp", "24mp", "48mp")

SIZE_CLASS_DIMENSIONS = {
    "1mp": (1280, 853),
    "12mp": (4000, 3000),
    "24mp": (6000, 4000),
    "48mp": (8000, 6000),
}

DEFAULT_COMMITTED_12MP = (
    "codecs/libavif-rs/upstream/libavif/tests/data/dog_exif_extended_xmp_icc.jpg"
)
DEFAULT_COMMITTED_12MP_SHA256 = (
    "fc67748b1f04aba4ae38476adae70bd9c6157ee0d86db1e93c05aca5815b42e4"
)

# Canonical ISA feature flags always emitted in `host.isa`.
CORE_ISA_FLAGS = (
    "avx2",
    "avx512f",
    "neon",
    "dotprod",
    "i8mm",
)

X86_LINUX_FLAGS = (
    "sse2",
    "ssse3",
    "sse4_1",
    "sse4_2",
    "avx",
    "avx2",
    "fma",
    "bmi2",
    "f16c",
    "avx512f",
    "avx512bw",
    "avx512vl",
    "avx512dq",
    "avx512vnni",
)

ARM_LINUX_FLAG_MAP = {
    "neon": ("asimd",),
    "dotprod": ("asimddp",),
    "i8mm": ("i8mm",),
    "bf16": ("bf16",),
    "fp16": ("fphp", "asimdhp"),
    "sve": ("sve",),
    "sve2": ("sve2",),
}

MACOS_SYSCTL_KEYS = (
    "machdep.cpu.brand_string",
    "hw.model",
    "hw.physicalcpu",
    "hw.logicalcpu",
    "hw.memsize",
    "hw.optional.neon",
    "hw.optional.AdvSIMD",
    "hw.optional.arm.FEAT_DotProd",
    "hw.optional.arm.FEAT_I8MM",
    "hw.optional.arm.FEAT_BF16",
    "hw.optional.arm.FEAT_FP16",
    "hw.optional.arm.FEAT_SVE",
    "hw.optional.avx2_0",
    "hw.optional.avx512f",
    "hw.optional.avx512bw",
    "hw.optional.avx512vl",
    "hw.optional.avx512dq",
)

# Arm implementer 0x41 part IDs (from Arm Architecture Reference Manual).
ARM_PART_NAMES = {
    "0xd0c": "ARM Neoverse N1",
    "0xd40": "ARM Neoverse V1",
    "0xd49": "ARM Neoverse N2",
    "0xd4f": "ARM Neoverse V2",
    "0xd84": "ARM Neoverse V3",
    "0xd8e": "ARM Neoverse N3",
    "0xd0b": "ARM Cortex-A76",
    "0xd0d": "ARM Cortex-A77",
    "0xd41": "ARM Cortex-A78",
    "0xd44": "ARM Cortex-X1",
    "0xd4a": "ARM Neoverse E1",
}

METRIC_DIRECTIONS = {
    "single_image_p50_ms": "lower_is_better",
    "single_image_p95_ms": "lower_is_better",
    "peak_rss_mib": "lower_is_better",
    "batch_throughput_img_s": "higher_is_better",
}

MAD_TO_SIGMA = 1.4826
IQR_TO_SIGMA = 1.3489795003921634

DEFAULT_PROBE_TIMEOUT_S = 15.0
GIT_PROBE_TIMEOUT_S = 30.0
TOOLCHAIN_PROBE_TIMEOUT_S = 120.0


def utc_now_iso() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _parse_int(value: Optional[str]) -> Optional[int]:
    if value is None:
        return None
    text = value.strip()
    if not text:
        return None
    try:
        return int(text)
    except ValueError:
        return None


def _compute_v1_scope(machine: str, isa: Mapping[str, bool]) -> tuple[str, list[str]]:
    mach = machine.lower()
    if mach in ("x86_64", "amd64"):
        if isa.get("avx2"):
            v1_level = "AVX2"
        elif isa.get("sse4_1"):
            v1_level = "SSE4.1"
        elif isa.get("sse2"):
            v1_level = "SSE2"
        else:
            v1_level = "scalar"
        above = [
            name
            for name in ("avx512f", "avx512bw", "avx512vl", "avx512dq", "avx512vnni")
            if isa.get(name)
        ]
        return v1_level, above

    if mach in ("arm64", "aarch64"):
        v1_level = "NEON" if isa.get("neon") else "scalar"
        above = [
            name
            for name in ("dotprod", "i8mm", "bf16", "fp16", "sve", "sve2")
            if isa.get(name)
        ]
        return v1_level, above

    return "scalar", []


def parse_lscpu_model_name(lscpu_text: Optional[str]) -> Optional[str]:
    if not lscpu_text:
        return None
    for line in lscpu_text.splitlines():
        key, sep, value = line.partition(":")
        if not sep:
            continue
        if key.strip().lower() == "model name":
            candidate = value.strip()
            if candidate and candidate != "-":
                return candidate
    return None


def parse_linux_cpuinfo(
    text: str,
    machine: str,
    lscpu_text: Optional[str] = None,
) -> dict[str, Any]:
    """Parse /proc/cpuinfo (and optional lscpu text) into structured host ISA data.

    AVX-512 and all other ISA extensions are read exclusively from the `flags`
    or `Features` fields of /proc/cpuinfo and are never inferred from CPU model
    strings or runner labels.
    """
    blocks: list[dict[str, str]] = []
    current: dict[str, str] = {}
    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line:
            if current:
                blocks.append(current)
                current = {}
            continue
        key, sep, value = line.partition(":")
        if sep:
            current[key.strip().lower()] = value.strip()
    if current:
        blocks.append(current)

    processor_blocks = [b for b in blocks if "processor" in b]
    logical_cores = len(processor_blocks)

    physical_core_pairs: set[tuple[str, str]] = set()
    cpu_cores_field: Optional[int] = None
    for block in processor_blocks:
        phys_id = block.get("physical id")
        core_id = block.get("core id")
        if phys_id is not None and core_id is not None:
            physical_core_pairs.add((phys_id, core_id))
        if cpu_cores_field is None and "cpu cores" in block:
            cpu_cores_field = _parse_int(block.get("cpu cores"))

    if physical_core_pairs:
        physical_cores = len(physical_core_pairs)
    elif cpu_cores_field is not None and cpu_cores_field > 0:
        physical_cores = cpu_cores_field
    else:
        physical_cores = logical_cores

    raw_flags: set[str] = set()
    model_name: Optional[str] = None
    implementer: Optional[str] = None
    part: Optional[str] = None
    hardware_field: Optional[str] = None

    for block in blocks:
        if not raw_flags:
            flag_str = block.get("flags") or block.get("features")
            if flag_str:
                raw_flags.update(tok.strip().lower() for tok in flag_str.split() if tok.strip())
        if model_name is None:
            model_name = block.get("model name") or block.get("model")
        if implementer is None and "cpu implementer" in block:
            implementer = block["cpu implementer"].lower()
        if part is None and "cpu part" in block:
            part = block["cpu part"].lower()
        if hardware_field is None and "hardware" in block:
            hardware_field = block["hardware"]

    if not model_name:
        lscpu_model = parse_lscpu_model_name(lscpu_text)
        if lscpu_model:
            model_name = lscpu_model
        elif implementer == "0x41" and part in ARM_PART_NAMES:
            model_name = ARM_PART_NAMES[part]
        elif hardware_field:
            model_name = hardware_field
        elif implementer and part:
            model_name = f"ARM implementer {implementer} part {part}"
        else:
            model_name = "unknown"

    isa: dict[str, bool] = {flag: False for flag in CORE_ISA_FLAGS}
    mach = machine.lower()
    if mach in ("x86_64", "amd64"):
        for flag in X86_LINUX_FLAGS:
            isa[flag] = flag in raw_flags
    elif mach in ("arm64", "aarch64"):
        for canonical, aliases in ARM_LINUX_FLAG_MAP.items():
            isa[canonical] = any(alias in raw_flags for alias in aliases)
    else:
        for flag in X86_LINUX_FLAGS:
            isa[flag] = flag in raw_flags
        for canonical, aliases in ARM_LINUX_FLAG_MAP.items():
            isa[canonical] = any(alias in raw_flags for alias in aliases)

    v1_scope, above_v1 = _compute_v1_scope(machine, isa)
    neoverse_verified = (
        mach in ("arm64", "aarch64")
        and (
            "neoverse" in model_name.lower()
            or (implementer == "0x41" and part in {"0xd0c", "0xd40", "0xd49", "0xd4a", "0xd4f", "0xd84", "0xd8e"})
        )
    )

    return {
        "cpu_model": model_name,
        "physical_cores": physical_cores,
        "logical_cores": logical_cores,
        "isa": isa,
        "v1_simd_scope": v1_scope,
        "above_v1_scope": above_v1,
        "isa_detection_source": "/proc/cpuinfo",
        "avx512_inferred_from_runner": False,
        "neoverse_verified": neoverse_verified,
        "arm_cpu_implementer": implementer,
        "arm_cpu_part": part,
    }


def parse_macos_sysctl(values: Mapping[str, str], machine: str) -> dict[str, Any]:
    """Parse macOS sysctl key/value output into structured host ISA data."""

    def flag_on(key: str) -> bool:
        return values.get(key, "").strip() == "1"

    cpu_model = values.get("machdep.cpu.brand_string", "").strip()
    hw_model = values.get("hw.model", "").strip()
    if not cpu_model:
        cpu_model = hw_model or "unknown"

    physical_cores = _parse_int(values.get("hw.physicalcpu")) or 0
    logical_cores = _parse_int(values.get("hw.logicalcpu")) or physical_cores
    mem_bytes = _parse_int(values.get("hw.memsize"))
    memory_mib = int(mem_bytes // (1024 * 1024)) if mem_bytes else None

    isa: dict[str, bool] = {flag: False for flag in CORE_ISA_FLAGS}
    isa["neon"] = flag_on("hw.optional.neon") or flag_on("hw.optional.AdvSIMD")
    isa["dotprod"] = flag_on("hw.optional.arm.FEAT_DotProd")
    isa["i8mm"] = flag_on("hw.optional.arm.FEAT_I8MM")
    isa["bf16"] = flag_on("hw.optional.arm.FEAT_BF16")
    isa["fp16"] = flag_on("hw.optional.arm.FEAT_FP16")
    isa["sve"] = flag_on("hw.optional.arm.FEAT_SVE")
    isa["avx2"] = flag_on("hw.optional.avx2_0")
    isa["avx512f"] = flag_on("hw.optional.avx512f")
    isa["avx512bw"] = flag_on("hw.optional.avx512bw")
    isa["avx512vl"] = flag_on("hw.optional.avx512vl")
    isa["avx512dq"] = flag_on("hw.optional.avx512dq")

    v1_scope, above_v1 = _compute_v1_scope(machine, isa)
    return {
        "cpu_model": cpu_model,
        "hw_model": hw_model or None,
        "physical_cores": physical_cores,
        "logical_cores": logical_cores,
        "memory_mib": memory_mib,
        "isa": isa,
        "v1_simd_scope": v1_scope,
        "above_v1_scope": above_v1,
        "isa_detection_source": "sysctl",
        "avx512_inferred_from_runner": False,
        "neoverse_verified": False,
    }


def classify_hardware_class(system: str, machine: str) -> str:
    sys_low = system.lower()
    mach_low = machine.lower()
    if sys_low == "darwin" and mach_low in ("arm64", "aarch64"):
        return "macos-arm64"
    if sys_low == "linux" and mach_low in ("arm64", "aarch64"):
        return "linux-arm64-neoverse"
    if sys_low == "linux" and mach_low in ("x86_64", "amd64"):
        return "linux-x86_64"
    return f"other-{sys_low}-{mach_low}"


def _run_capture(
    command: Sequence[str],
    timeout: float = DEFAULT_PROBE_TIMEOUT_S,
    *,
    warn_on_error: bool = False,
) -> Optional[str]:
    cmd_list = list(command)
    try:
        result = subprocess.run(
            cmd_list,
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
    except subprocess.TimeoutExpired:
        print(
            f"warning: probe command {cmd_list!r} timed out after {timeout:.1f}s",
            file=sys.stderr,
        )
        return None
    except OSError:
        return None
    if result.returncode != 0:
        if warn_on_error:
            detail = (result.stderr or "").strip()
            suffix = f": {detail[-200:]}" if detail else ""
            print(
                f"warning: probe command {cmd_list!r} exited with status {result.returncode}{suffix}",
                file=sys.stderr,
            )
        return None
    return result.stdout.strip()


def _detect_linux_memory_mib() -> Optional[int]:
    meminfo = Path("/proc/meminfo")
    if not meminfo.exists():
        return None
    try:
        for line in meminfo.read_text(errors="replace").splitlines():
            if line.startswith("MemTotal:"):
                parts = line.split()
                if len(parts) >= 2 and parts[1].isdigit():
                    return int(parts[1]) // 1024
    except OSError:
        return None
    return None


def _detect_git_metadata(repo_root: Optional[Path] = None) -> tuple[str, Optional[str], Optional[bool]]:
    cwd_args = ["-C", str(repo_root)] if repo_root else []
    commit = _run_capture(
        ["git", *cwd_args, "rev-parse", "HEAD"],
        timeout=GIT_PROBE_TIMEOUT_S,
    )
    if not commit:
        commit = os.environ.get("GITHUB_SHA", "unknown")
    branch = _run_capture(
        ["git", *cwd_args, "rev-parse", "--abbrev-ref", "HEAD"],
        timeout=GIT_PROBE_TIMEOUT_S,
    )
    if not branch:
        branch = os.environ.get("GITHUB_REF_NAME")
    status = _run_capture(
        ["git", *cwd_args, "status", "--porcelain"],
        timeout=GIT_PROBE_TIMEOUT_S,
    )
    dirty: Optional[bool] = None if status is None else bool(status.strip())
    return commit, branch, dirty


def _detect_rust_toolchain(timeout: float = TOOLCHAIN_PROBE_TIMEOUT_S) -> str:
    out = _run_capture(["rustc", "-vV"], timeout=timeout, warn_on_error=True)
    if not out:
        return "unavailable"
    lines = [line.strip() for line in out.splitlines() if line.strip()]
    version = lines[0] if lines else "unknown"
    host_line = next((l for l in lines if l.startswith("host:")), "")
    return f"{version} ({host_line})" if host_line else version


def detect_host_capabilities(
    *,
    hardware_class_override: Optional[str] = None,
    environment_label: Optional[str] = None,
    repo_root: Optional[Path] = None,
) -> dict[str, Any]:
    """Detect exact runtime ISA, CPU, OS, toolchain, and commit metadata."""
    system = platform.system()
    machine = platform.machine()

    if system == "Linux":
        cpuinfo_path = Path("/proc/cpuinfo")
        cpuinfo_text = cpuinfo_path.read_text(errors="replace") if cpuinfo_path.exists() else ""
        lscpu_text = _run_capture(["lscpu"])
        parsed = parse_linux_cpuinfo(cpuinfo_text, machine, lscpu_text=lscpu_text)
        parsed["memory_mib"] = _detect_linux_memory_mib()
        os_version = platform.platform()
    elif system == "Darwin":
        sysctl_values: dict[str, str] = {}
        for key in MACOS_SYSCTL_KEYS:
            value = _run_capture(["sysctl", "-n", key])
            if value is not None:
                sysctl_values[key] = value
        parsed = parse_macos_sysctl(sysctl_values, machine)
        sw_prod = _run_capture(["sw_vers", "-productVersion"]) or platform.mac_ver()[0]
        sw_build = _run_capture(["sw_vers", "-buildVersion"]) or ""
        os_version = f"macOS {sw_prod}" + (f" ({sw_build})" if sw_build else "")
    else:
        isa = {flag: False for flag in CORE_ISA_FLAGS}
        v1_scope, above_v1 = _compute_v1_scope(machine, isa)
        parsed = {
            "cpu_model": platform.processor() or "unknown",
            "physical_cores": os.cpu_count() or 0,
            "logical_cores": os.cpu_count() or 0,
            "memory_mib": None,
            "isa": isa,
            "v1_simd_scope": v1_scope,
            "above_v1_scope": above_v1,
            "isa_detection_source": "platform_fallback",
            "avx512_inferred_from_runner": False,
            "neoverse_verified": False,
        }
        os_version = platform.platform()

    hardware_class = hardware_class_override or classify_hardware_class(system, machine)
    if environment_label:
        availability = environment_label
    elif os.environ.get("GITHUB_ACTIONS") == "true":
        availability = "ci_hosted"
    else:
        availability = "dev_machine_only"

    commit_sha, git_branch, git_dirty = _detect_git_metadata(repo_root)
    rust_toolchain = _detect_rust_toolchain()

    host_record = {
        "os_name": system,
        "os_version": os_version,
        "kernel_release": platform.release(),
        "machine": machine,
        "cpu_model": parsed["cpu_model"],
        "hw_model": parsed.get("hw_model"),
        "physical_cores": parsed["physical_cores"],
        "logical_cores": parsed["logical_cores"],
        "memory_mib": parsed.get("memory_mib"),
        "rust_toolchain": rust_toolchain,
        "runner_name": os.environ.get("RUNNER_NAME") or None,
        "runner_os": os.environ.get("RUNNER_OS") or None,
        "runner_arch": os.environ.get("RUNNER_ARCH") or None,
        "isa_detection_source": parsed["isa_detection_source"],
        "avx512_inferred_from_runner": False,
        "neoverse_verified": parsed.get("neoverse_verified", False),
        "isa": parsed["isa"],
        "v1_simd_scope": parsed["v1_simd_scope"],
        "above_v1_scope": parsed["above_v1_scope"],
    }
    if parsed.get("arm_cpu_implementer") is not None:
        host_record["arm_cpu_implementer"] = parsed["arm_cpu_implementer"]
    if parsed.get("arm_cpu_part") is not None:
        host_record["arm_cpu_part"] = parsed["arm_cpu_part"]

    return {
        "hardware_class": hardware_class,
        "availability": availability,
        "commit_sha": commit_sha,
        "git_branch": git_branch,
        "git_dirty": git_dirty,
        "host": host_record,
    }


def nearest_rank_percentile(values: Sequence[float], percentile: float) -> float:
    """Compute nearest-rank percentile (consistent with scripts/bench/compare-sharp.py)."""
    if not values:
        raise ValueError("cannot compute percentile of empty sequence")
    if not (0.0 < percentile <= 100.0):
        raise ValueError(f"percentile must be in (0, 100], got {percentile}")
    ordered = sorted(float(v) for v in values)
    for item in ordered:
        if not math.isfinite(item):
            raise ValueError(f"non-finite sample value: {item}")
    rank = max(1, math.ceil((percentile / 100.0) * len(ordered)))
    return ordered[rank - 1]


def _quartiles(ordered: Sequence[float]) -> tuple[float, float]:
    n = len(ordered)
    if n == 1:
        return ordered[0], ordered[0]
    mid = n // 2
    lower = ordered[:mid]
    upper = ordered[mid:] if n % 2 == 0 else ordered[mid + 1 :]
    return statistics.median(lower), statistics.median(upper)


def compute_baseline_stats(values: Sequence[float]) -> dict[str, float]:
    """Compute robust baseline statistics (median, MAD, IQR, and noise floor %)."""
    if not values:
        raise ValueError("cannot compute baseline stats for empty sequence")
    ordered = sorted(float(v) for v in values)
    for item in ordered:
        if not math.isfinite(item):
            raise ValueError(f"non-finite baseline value: {item}")

    med = float(statistics.median(ordered))
    deviations = [abs(v - med) for v in ordered]
    mad = float(statistics.median(deviations))
    mad_sigma = MAD_TO_SIGMA * mad

    q1, q3 = _quartiles(ordered)
    iqr = float(q3 - q1)
    iqr_sigma = iqr / IQR_TO_SIGMA

    # Use the larger robust dispersion estimator so discrete/bimodal runner
    # jitter is not underestimated when MAD collapses to zero.
    robust_sigma = max(mad_sigma, iqr_sigma)
    noise_floor_pct = (robust_sigma / abs(med) * 100.0) if med != 0.0 else 0.0

    return {
        "count": len(ordered),
        "median": round(med, 6),
        "min": round(ordered[0], 6),
        "max": round(ordered[-1], 6),
        "mad": round(mad, 6),
        "mad_sigma": round(mad_sigma, 6),
        "q1": round(q1, 6),
        "q3": round(q3, 6),
        "iqr": round(iqr, 6),
        "iqr_sigma": round(iqr_sigma, 6),
        "robust_sigma": round(robust_sigma, 6),
        "noise_floor_pct": round(noise_floor_pct, 4),
    }


def load_history(path: Path) -> list[dict[str, Any]]:
    """Load benchmark history from a JSONL or JSON array file."""
    if not path.exists():
        return []
    text = path.read_text(encoding="utf-8").strip()
    if not text:
        return []
    if text.startswith("["):
        data = json.loads(text)
        if not isinstance(data, list):
            raise ValueError(f"{path}: expected JSON array")
        return [entry for entry in data if isinstance(entry, dict)]

    records: list[dict[str, Any]] = []
    for lineno, line in enumerate(text.splitlines(), start=1):
        stripped = line.strip()
        if not stripped:
            continue
        item = json.loads(stripped)
        if not isinstance(item, dict):
            raise ValueError(f"{path}:{lineno}: expected JSON object per line")
        records.append(item)
    return records


def save_history(path: Path, records: Sequence[dict[str, Any]]) -> None:
    """Write history records in JSONL (default) or JSON array format."""
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.suffix.lower() == ".json":
        path.write_text(json.dumps(list(records), indent=2) + "\n", encoding="utf-8")
        return
    with path.open("w", encoding="utf-8") as handle:
        for record in records:
            handle.write(json.dumps(record, separators=(",", ":")) + "\n")


def append_history(
    path: Path,
    record: dict[str, Any],
    *,
    max_entries: Optional[int] = None,
    deduplicate: bool = True,
) -> list[dict[str, Any]]:
    """Append a run record to history, deduplicating by run_id when requested."""
    existing = load_history(path)
    run_id = record.get("run_id")
    if deduplicate and run_id:
        existing = [item for item in existing if item.get("run_id") != run_id]
    existing.append(record)
    if max_entries is not None and max_entries > 0 and len(existing) > max_entries:
        existing = existing[-max_entries:]
    save_history(path, existing)
    return existing


def _extract_workload_map(run_record: Mapping[str, Any]) -> dict[str, dict[str, Any]]:
    workloads = run_record.get("workloads", [])
    result: dict[str, dict[str, Any]] = {}
    for entry in workloads:
        if isinstance(entry, dict) and entry.get("workload_id"):
            result[str(entry["workload_id"])] = entry
    return result


def _metric_delta_and_regression(
    metric_name: str,
    baseline_value: float,
    current_value: float,
) -> tuple[float, float]:
    """Return (signed_delta_pct, regression_pct).

    `signed_delta_pct` is always `(current - baseline) / baseline * 100`.
    `regression_pct` is positive when performance/resource usage got worse:
      - lower_is_better (latency, RSS): `(current - baseline) / baseline * 100`
      - higher_is_better (throughput):  `(baseline - current) / baseline * 100`
    """
    if baseline_value == 0.0:
        return 0.0, 0.0
    signed_delta_pct = (current_value - baseline_value) / baseline_value * 100.0
    direction = METRIC_DIRECTIONS.get(metric_name, "lower_is_better")
    if direction == "higher_is_better":
        regression_pct = -signed_delta_pct
    else:
        regression_pct = signed_delta_pct
    return round(signed_delta_pct, 3), round(regression_pct, 3)


def _metric_threshold(
    metric_name: str,
    noise_floor_pct: float,
    *,
    min_threshold_pct: float,
    rss_min_threshold_pct: float,
    noise_multiplier: float,
) -> float:
    floor = rss_min_threshold_pct if metric_name == "peak_rss_mib" else min_threshold_pct
    return round(max(floor, noise_multiplier * noise_floor_pct), 3)


def evaluate_against_history(
    current_run: Mapping[str, Any],
    history_runs: Sequence[Mapping[str, Any]],
    *,
    window: int = 20,
    min_history_runs: int = 5,
    min_threshold_pct: float = 10.0,
    rss_min_threshold_pct: float = 10.0,
    noise_multiplier: float = 3.0,
) -> dict[str, Any]:
    """Compare a run against rolling history grouped by (hardware_class, cpu_model, workload_id)."""
    hw_class = str(current_run.get("hardware_class", "unknown"))
    cpu_model = str(current_run.get("host", {}).get("cpu_model", "unknown"))
    current_run_id = current_run.get("run_id")

    same_host_runs: list[Mapping[str, Any]] = []
    other_cpu_models: set[str] = set()
    for hist in history_runs:
        if current_run_id and hist.get("run_id") == current_run_id:
            continue
        if hist.get("hardware_class") != hw_class:
            continue
        hist_cpu = str(hist.get("host", {}).get("cpu_model", "unknown"))
        if hist_cpu == cpu_model:
            same_host_runs.append(hist)
        else:
            other_cpu_models.add(hist_cpu)

    comparisons: list[dict[str, Any]] = []
    regressions: list[dict[str, Any]] = []
    calibrated_count = 0
    uncalibrated_count = 0

    for workload in current_run.get("workloads", []):
        workload_id = str(workload.get("workload_id", "unknown"))
        size_class = str(workload.get("size_class", "unknown"))
        status = str(workload.get("status", "unavailable"))
        if status != "ok":
            comparisons.append(
                {
                    "workload_id": workload_id,
                    "size_class": size_class,
                    "metric": None,
                    "status": status,
                    "reason": workload.get("unavailable_reason") or "workload not executed",
                }
            )
            continue

        metrics = workload.get("metrics") or {}
        for metric_name, direction in METRIC_DIRECTIONS.items():
            current_val = metrics.get(metric_name)
            if current_val is None:
                continue
            current_val_f = float(current_val)

            hist_values: list[float] = []
            for hist in same_host_runs:
                w_map = _extract_workload_map(hist)
                hw_entry = w_map.get(workload_id)
                if not hw_entry or hw_entry.get("status") != "ok":
                    continue
                val = (hw_entry.get("metrics") or {}).get(metric_name)
                if val is not None and math.isfinite(float(val)):
                    hist_values.append(float(val))

            if window > 0 and len(hist_values) > window:
                hist_values = hist_values[-window:]

            if len(hist_values) < min_history_runs:
                uncalibrated_count += 1
                entry = {
                    "workload_id": workload_id,
                    "size_class": size_class,
                    "metric": metric_name,
                    "direction": direction,
                    "current": round(current_val_f, 4),
                    "baseline_median": round(statistics.median(hist_values), 4) if hist_values else None,
                    "history_samples": len(hist_values),
                    "min_history_runs": min_history_runs,
                    "noise_floor_pct": None,
                    "effective_threshold_pct": None,
                    "delta_pct": None,
                    "regression_pct": None,
                    "status": "insufficient_history",
                    "reason": (
                        f"need at least {min_history_runs} matching runs on "
                        f"({hw_class}, {cpu_model}) to calibrate noise floor "
                        f"(have {len(hist_values)})"
                    ),
                }
                comparisons.append(entry)
                continue

            calibrated_count += 1
            stats = compute_baseline_stats(hist_values)
            delta_pct, regression_pct = _metric_delta_and_regression(
                metric_name, stats["median"], current_val_f
            )
            threshold_pct = _metric_threshold(
                metric_name,
                stats["noise_floor_pct"],
                min_threshold_pct=min_threshold_pct,
                rss_min_threshold_pct=rss_min_threshold_pct,
                noise_multiplier=noise_multiplier,
            )

            if regression_pct > threshold_pct:
                verdict = "regression"
            elif regression_pct < -threshold_pct:
                verdict = "improved"
            else:
                verdict = "ok"

            entry = {
                "workload_id": workload_id,
                "size_class": size_class,
                "metric": metric_name,
                "direction": direction,
                "current": round(current_val_f, 4),
                "baseline_median": round(stats["median"], 4),
                "history_samples": stats["count"],
                "min_history_runs": min_history_runs,
                "baseline_stats": stats,
                "noise_floor_pct": stats["noise_floor_pct"],
                "effective_threshold_pct": threshold_pct,
                "delta_pct": delta_pct,
                "regression_pct": regression_pct,
                "status": verdict,
            }
            comparisons.append(entry)
            if verdict == "regression":
                regressions.append(entry)

    return {
        "mode": "rolling_history",
        "hardware_class": hw_class,
        "cpu_model": cpu_model,
        "other_cpu_models_in_class": sorted(other_cpu_models),
        "matching_history_runs": len(same_host_runs),
        "parameters": {
            "window": window,
            "min_history_runs": min_history_runs,
            "min_threshold_pct": min_threshold_pct,
            "rss_min_threshold_pct": rss_min_threshold_pct,
            "noise_multiplier": noise_multiplier,
        },
        "calibrated_metrics": calibrated_count,
        "uncalibrated_metrics": uncalibrated_count,
        "regression_count": len(regressions),
        "passed": len(regressions) == 0,
        "comparisons": comparisons,
        "regressions": regressions,
    }


def evaluate_paired(
    base_run: Mapping[str, Any],
    head_run: Mapping[str, Any],
    *,
    min_threshold_pct: float = 10.0,
    rss_min_threshold_pct: float = 10.0,
    noise_multiplier: float = 3.0,
) -> dict[str, Any]:
    """Compare a paired base run against a head run on the same hardware/CPU."""
    base_hw = str(base_run.get("hardware_class", "unknown"))
    head_hw = str(head_run.get("hardware_class", "unknown"))
    base_cpu = str(base_run.get("host", {}).get("cpu_model", "unknown"))
    head_cpu = str(head_run.get("host", {}).get("cpu_model", "unknown"))

    if base_hw != head_hw or base_cpu != head_cpu:
        return {
            "mode": "paired",
            "hardware_class": head_hw,
            "cpu_model": head_cpu,
            "base_hardware_class": base_hw,
            "base_cpu_model": base_cpu,
            "base_commit_sha": base_run.get("commit_sha"),
            "head_commit_sha": head_run.get("commit_sha"),
            "incomparable_host": True,
            "reason": (
                f"paired comparison requires matching (hardware_class, cpu_model): "
                f"base=({base_hw}, {base_cpu}) vs head=({head_hw}, {head_cpu})"
            ),
            "calibrated_metrics": 0,
            "uncalibrated_metrics": 0,
            "regression_count": 0,
            "passed": False,
            "comparisons": [],
            "regressions": [],
        }

    base_map = _extract_workload_map(base_run)
    comparisons: list[dict[str, Any]] = []
    regressions: list[dict[str, Any]] = []
    calibrated_count = 0

    for head_w in head_run.get("workloads", []):
        workload_id = str(head_w.get("workload_id", "unknown"))
        size_class = str(head_w.get("size_class", "unknown"))
        if head_w.get("status") != "ok":
            comparisons.append(
                {
                    "workload_id": workload_id,
                    "size_class": size_class,
                    "metric": None,
                    "status": str(head_w.get("status", "unavailable")),
                    "reason": head_w.get("unavailable_reason") or "head workload unavailable",
                }
            )
            continue

        base_w = base_map.get(workload_id)
        if not base_w or base_w.get("status") != "ok":
            comparisons.append(
                {
                    "workload_id": workload_id,
                    "size_class": size_class,
                    "metric": None,
                    "status": "unavailable",
                    "reason": "missing matching ok workload in base run",
                }
            )
            continue

        base_samples = [
            float(x) for x in (base_w.get("samples_ms") or []) if math.isfinite(float(x))
        ]
        head_samples = [
            float(x) for x in (head_w.get("samples_ms") or []) if math.isfinite(float(x))
        ]
        sample_noise_pct = 0.0
        if len(base_samples) >= 3:
            sample_noise_pct = max(
                sample_noise_pct, compute_baseline_stats(base_samples)["noise_floor_pct"]
            )
        if len(head_samples) >= 3:
            sample_noise_pct = max(
                sample_noise_pct, compute_baseline_stats(head_samples)["noise_floor_pct"]
            )

        base_metrics = base_w.get("metrics") or {}
        head_metrics = head_w.get("metrics") or {}

        for metric_name, direction in METRIC_DIRECTIONS.items():
            b_val = base_metrics.get(metric_name)
            h_val = head_metrics.get(metric_name)
            if b_val is None or h_val is None:
                continue
            b_f = float(b_val)
            h_f = float(h_val)
            calibrated_count += 1

            metric_noise = (
                sample_noise_pct
                if metric_name in ("single_image_p50_ms", "single_image_p95_ms")
                else 0.0
            )
            delta_pct, regression_pct = _metric_delta_and_regression(metric_name, b_f, h_f)
            threshold_pct = _metric_threshold(
                metric_name,
                metric_noise,
                min_threshold_pct=min_threshold_pct,
                rss_min_threshold_pct=rss_min_threshold_pct,
                noise_multiplier=noise_multiplier,
            )

            if regression_pct > threshold_pct:
                verdict = "regression"
            elif regression_pct < -threshold_pct:
                verdict = "improved"
            else:
                verdict = "ok"

            entry = {
                "workload_id": workload_id,
                "size_class": size_class,
                "metric": metric_name,
                "direction": direction,
                "current": round(h_f, 4),
                "baseline_median": round(b_f, 4),
                "history_samples": len(base_samples) if base_samples else 1,
                "noise_floor_pct": round(metric_noise, 4),
                "effective_threshold_pct": threshold_pct,
                "delta_pct": delta_pct,
                "regression_pct": regression_pct,
                "status": verdict,
            }
            comparisons.append(entry)
            if verdict == "regression":
                regressions.append(entry)

    return {
        "mode": "paired",
        "hardware_class": head_hw,
        "cpu_model": head_cpu,
        "base_commit_sha": base_run.get("commit_sha"),
        "head_commit_sha": head_run.get("commit_sha"),
        "incomparable_host": False,
        "parameters": {
            "min_threshold_pct": min_threshold_pct,
            "rss_min_threshold_pct": rss_min_threshold_pct,
            "noise_multiplier": noise_multiplier,
        },
        "calibrated_metrics": calibrated_count,
        "uncalibrated_metrics": 0,
        "regression_count": len(regressions),
        "passed": len(regressions) == 0,
        "comparisons": comparisons,
        "regressions": regressions,
    }


# ---------------------------------------------------------------------------
# Benchmark execution helpers
# ---------------------------------------------------------------------------


def parse_max_rss_bytes(stderr: str, is_linux: bool) -> Optional[int]:
    for line in stderr.splitlines():
        if is_linux and "Maximum resident set size (kbytes)" in line:
            try:
                return int(line.rsplit(":", 1)[1].strip()) * 1024
            except ValueError:
                return None
        if not is_linux and "maximum resident set size" in line:
            parts = line.strip().split()
            if parts and parts[0].isdigit():
                return int(parts[0])
    return None


def parse_cli_report(stdout: str) -> dict[str, Any]:
    parsed: dict[str, Any] = {}
    for line in stdout.splitlines():
        if not line.startswith("report:"):
            continue
        for token in line.split()[1:]:
            key, sep, value = token.partition("=")
            if not sep:
                continue
            if value.isdigit():
                parsed[key] = int(value)
            else:
                parsed[key] = value
    return parsed


def _generate_ppm(path: Path, width: int, height: int) -> None:
    """Generate a deterministic, non-trivial RGB PPM image in pure Python."""
    # Construct a repeating tiled texture row (256-pixel period) with smooth
    # gradients and high-frequency detail so JPEG compression is deterministic
    # without taking minutes in Python for 48 MP.
    tile_w = 256
    tile_h = 256
    tile_rows: list[bytes] = []
    for y in range(tile_h):
        row = bytearray(tile_w * 3)
        for x in range(tile_w):
            idx = x * 3
            row[idx] = (x * 3 + y * 5 + ((x ^ y) & 0x3F)) & 0xFF
            row[idx + 1] = (x * 7 + y * 2 + ((x * y) >> 4)) & 0xFF
            row[idx + 2] = (x + y * 9 + ((x ^ (y >> 1)) & 0x7F)) & 0xFF
        tile_rows.append(bytes(row))

    repeats = (width // tile_w) + 1
    row_bytes_len = width * 3
    header = f"P6\n{width} {height}\n255\n".encode("ascii")
    with path.open("wb") as handle:
        handle.write(header)
        cached_full_rows = [(tr * repeats)[:row_bytes_len] for tr in tile_rows]
        for y in range(height):
            handle.write(cached_full_rows[y % tile_h])


def _find_cjpeg() -> Optional[str]:
    found = shutil.which("cjpeg")
    if found:
        return found
    homebrew = Path("/opt/homebrew/opt/jpeg-turbo/bin/cjpeg")
    if homebrew.exists():
        return str(homebrew)
    return None


def _create_synthetic_jpeg(target: Path, width: int, height: int, seed: int = 7) -> tuple[bool, Optional[str]]:
    if target.exists():
        return True, None
    target.parent.mkdir(parents=True, exist_ok=True)

    magick = shutil.which("magick")
    if magick:
        cmd = [
            magick,
            "-size",
            f"{width}x{height}",
            "-seed",
            str(seed),
            "plasma:fractal",
            "-blur",
            "0x1.5",
            "-sampling-factor",
            "2x2",
            "-quality",
            "88",
            str(target),
        ]
        proc = subprocess.run(cmd, capture_output=True, text=True, check=False)
        if proc.returncode == 0 and target.exists():
            return True, None

    cjpeg = _find_cjpeg()
    if cjpeg:
        ppm = target.with_suffix(".ppm")
        try:
            _generate_ppm(ppm, width, height)
            proc = subprocess.run(
                [cjpeg, "-quality", "88", "-outfile", str(target), str(ppm)],
                capture_output=True,
                text=True,
                check=False,
            )
            if proc.returncode == 0 and target.exists():
                return True, None
            return False, f"cjpeg failed (rc={proc.returncode}): {proc.stderr.strip()[-200:]}"
        finally:
            if ppm.exists():
                ppm.unlink()

    return False, "neither ImageMagick (magick) nor cjpeg is available to generate synthetic JPEG"


def resolve_fixtures(
    *,
    repo_root: Path,
    corpus_dir: Optional[Path],
    work_dir: Path,
    size_classes: Sequence[str],
    prepare_synthetic: bool,
    batch_dir: Optional[Path],
    batch_count: int,
) -> tuple[dict[str, dict[str, Any]], dict[str, Any]]:
    """Resolve input fixtures for 1/12/24/48 MP classes and the batch directory."""
    fixtures: dict[str, dict[str, Any]] = {}
    corpus_single = (corpus_dir / "single") if corpus_dir else None

    for size_class in SIZE_CLASSES:
        if size_class not in size_classes:
            fixtures[size_class] = {
                "status": "unavailable",
                "reason": f"size class {size_class} excluded by --size-classes",
            }
            continue

        # 1. Check user-provided corpus_dir/single/<size_class>* or exact file.
        matched: Optional[Path] = None
        fixture_kind = "photo"
        if corpus_single and corpus_single.is_dir():
            for ext in ("jpg", "jpeg", "webp", "jxl", "avif"):
                candidates = sorted(corpus_single.glob(f"*{size_class}*.{ext}"))
                if not candidates:
                    mp_num = size_class.replace("mp", "mpx")
                    candidates = sorted(corpus_single.glob(f"*{mp_num}*.{ext}"))
                if candidates:
                    matched = candidates[0]
                    if "synthetic" in matched.name.lower():
                        fixture_kind = "synthetic"
                    break

        # 2. For 12mp, prefer the committed repository photograph if present.
        if matched is None and size_class == "12mp":
            committed = repo_root / DEFAULT_COMMITTED_12MP
            if committed.exists():
                actual_sha = sha256_file(committed)
                if actual_sha == DEFAULT_COMMITTED_12MP_SHA256:
                    matched = committed
                    fixture_kind = "photo"

        # 3. Optional deterministic synthetic fallback.
        if matched is None and prepare_synthetic:
            width, height = SIZE_CLASS_DIMENSIONS[size_class]
            synth_path = work_dir / "fixtures" / f"synthetic-{size_class}-{width}x{height}.jpg"
            ok, err = _create_synthetic_jpeg(synth_path, width, height)
            if ok:
                matched = synth_path
                fixture_kind = "synthetic"
            else:
                fixtures[size_class] = {
                    "status": "unavailable",
                    "reason": err or f"failed to generate synthetic fixture for {size_class}",
                }
                continue

        if matched is None:
            fixtures[size_class] = {
                "status": "unavailable",
                "reason": f"no fixture provided for {size_class} (pass --corpus-dir or --prepare-synthetic)",
            }
            continue

        fixtures[size_class] = {
            "status": "ready",
            "path": matched,
            "fixture_kind": fixture_kind,
            "sha256": sha256_file(matched),
            "bytes": matched.stat().st_size,
            "policy": "--use-rendered-icc" if matched.name == "dog_exif_extended_xmp_icc.jpg" else "--assume-srgb",
        }

    # Resolve batch fixtures.
    batch_info: dict[str, Any]
    resolved_batch_dir = batch_dir or ((corpus_dir / "small") if corpus_dir else None)
    if resolved_batch_dir and resolved_batch_dir.is_dir():
        batch_files = sorted(
            p for p in resolved_batch_dir.iterdir()
            if p.is_file() and p.suffix.lower() in (".jpg", ".jpeg", ".webp")
        )
        if batch_count > 0:
            batch_files = batch_files[:batch_count]
        if batch_files:
            batch_info = {
                "status": "ready",
                "files": batch_files,
                "fixture_kind": "synthetic"
                if any("small-" in f.name or "synthetic" in f.name for f in batch_files)
                else "photo",
            }
        else:
            batch_info = {
                "status": "unavailable",
                "reason": f"no JPEG/WebP images found in {resolved_batch_dir}",
            }
    elif prepare_synthetic and batch_count > 0:
        synth_batch = work_dir / "fixtures" / "small"
        synth_batch.mkdir(parents=True, exist_ok=True)
        files: list[Path] = []
        last_err: Optional[str] = None
        for idx in range(1, batch_count + 1):
            target = synth_batch / f"small-{idx:03d}.jpg"
            ok, err = _create_synthetic_jpeg(target, 640, 427, seed=idx)
            if not ok:
                last_err = err
                break
            files.append(target)
        if len(files) == batch_count:
            batch_info = {
                "status": "ready",
                "files": files,
                "fixture_kind": "synthetic",
            }
        else:
            batch_info = {
                "status": "unavailable",
                "reason": last_err or "failed to generate synthetic batch fixtures",
            }
    else:
        batch_info = {
            "status": "unavailable",
            "reason": "no batch fixture directory provided (pass --batch-dir or --prepare-synthetic)",
        }

    return fixtures, batch_info


def _time_command(cmd: Sequence[str]) -> dict[str, Any]:
    is_linux = sys.platform.startswith("linux")
    time_bin = Path("/usr/bin/time")
    if time_bin.exists():
        wrapped = [str(time_bin), "-v" if is_linux else "-l", *cmd]
    else:
        wrapped = list(cmd)

    start = time.monotonic()
    proc = subprocess.run(
        wrapped,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        errors="replace",
        check=False,
    )
    wall_ms = (time.monotonic() - start) * 1000.0
    rss_bytes = parse_max_rss_bytes(proc.stderr, is_linux) if time_bin.exists() else None
    report = parse_cli_report(proc.stdout)
    return {
        "returncode": proc.returncode,
        "wall_ms": wall_ms,
        "rss_bytes": rss_bytes,
        "report": report,
        "stderr_tail": proc.stderr[-800:],
    }


def _benchmark_single_workload(
    *,
    cli: Path,
    fixture: Mapping[str, Any],
    size_class: str,
    operation: str,
    output_ext: str,
    extra_args: Sequence[str],
    work_dir: Path,
    reps: int,
    warmups: int,
    target_width: int,
    target_height: int,
) -> dict[str, Any]:
    workload_id = f"{size_class}/{operation}"
    out_path = work_dir / "outputs" / f"{size_class}-{operation}.{output_ext}"
    out_path.parent.mkdir(parents=True, exist_ok=True)
    cmd = [
        str(cli),
        str(fixture["path"]),
        str(out_path),
        str(target_width),
        str(target_height),
        str(fixture["policy"]),
        "--budget-mb=2048",
        "--max-input-mb=512",
        "--max-output-mb=512",
        *extra_args,
    ]

    samples_ms: list[float] = []
    rss_samples: list[int] = []
    stage_buckets: dict[str, list[float]] = {}
    last_kernel_level: Optional[str] = None

    for rep in range(-warmups, reps):
        res = _time_command(cmd)
        if res["returncode"] != 0:
            return {
                "workload_id": workload_id,
                "size_class": size_class,
                "operation": operation,
                "status": "failed",
                "unavailable_reason": f"CLI exited {res['returncode']}: {res['stderr_tail'][-300:]}",
                "fixture_kind": fixture.get("fixture_kind"),
                "input_path": str(fixture["path"]),
                "input_sha256": fixture.get("sha256"),
                "input_bytes": fixture.get("bytes"),
                "metrics": {},
            }
        if rep < 0:
            continue
        samples_ms.append(round(res["wall_ms"], 3))
        if res["rss_bytes"] is not None:
            rss_samples.append(int(res["rss_bytes"]))
        report = res["report"]
        if isinstance(report.get("kernel_level"), str):
            last_kernel_level = report["kernel_level"]
        for stage_key in ("open_us", "decode_us", "transform_us", "encode_us", "total_us"):
            val = report.get(stage_key)
            if isinstance(val, int):
                stage_buckets.setdefault(stage_key[:-3], []).append(val / 1000.0)

    p50_ms = round(nearest_rank_percentile(samples_ms, 50.0), 3)
    p95_ms = round(nearest_rank_percentile(samples_ms, 95.0), 3)
    peak_rss_mib = round(max(rss_samples) / (1024.0 * 1024.0), 3) if rss_samples else None
    out_sha = sha256_file(out_path) if out_path.exists() else None
    out_bytes = out_path.stat().st_size if out_path.exists() else None

    stage_medians_ms = {
        k: round(statistics.median(vals), 3) for k, vals in stage_buckets.items() if vals
    }

    return {
        "workload_id": workload_id,
        "size_class": size_class,
        "operation": operation,
        "target_dimensions": [target_width, target_height],
        "status": "ok",
        "unavailable_reason": None,
        "fixture_kind": fixture.get("fixture_kind"),
        "input_path": str(fixture["path"]),
        "input_sha256": fixture.get("sha256"),
        "input_bytes": fixture.get("bytes"),
        "output_sha256": out_sha,
        "output_bytes": out_bytes,
        "kernel_level_reported": last_kernel_level,
        "metrics": {
            "single_image_p50_ms": p50_ms,
            "single_image_p95_ms": p95_ms,
            "batch_throughput_img_s": None,
            "peak_rss_mib": peak_rss_mib,
            "quality_scores": None,
        },
        "quality_status": "not_measured",
        "samples_ms": samples_ms,
        "stage_medians_ms": stage_medians_ms,
    }


def _benchmark_batch_workload(
    *,
    cli: Path,
    batch_info: Mapping[str, Any],
    work_dir: Path,
    reps: int,
    warmups: int,
) -> dict[str, Any]:
    workload_id = "batch/small_jpeg_to_webp_320w"
    if batch_info.get("status") != "ready":
        return {
            "workload_id": workload_id,
            "size_class": "batch",
            "operation": "small_jpeg_to_webp_320w",
            "status": "unavailable",
            "unavailable_reason": batch_info.get("reason") or "batch fixtures unavailable",
            "fixture_kind": None,
            "metrics": {
                "single_image_p50_ms": None,
                "single_image_p95_ms": None,
                "batch_throughput_img_s": None,
                "peak_rss_mib": None,
                "quality_scores": None,
            },
        }

    files: list[Path] = list(batch_info["files"])
    out_dir = work_dir / "batch_out"
    out_dir.mkdir(parents=True, exist_ok=True)
    throughputs: list[float] = []
    wall_samples_ms: list[float] = []
    peak_rss_bytes = 0

    for rep in range(-warmups, max(1, min(reps, 3))):
        start = time.monotonic()
        for idx, src in enumerate(files):
            dst = out_dir / f"out-{idx:03d}.webp"
            res = _time_command(
                [
                    str(cli),
                    str(src),
                    str(dst),
                    "320",
                    "213",
                    "--assume-srgb",
                    "--webp-quality=75",
                    "--transform-threads=1",
                    "--encoder-threads=1",
                ]
            )
            if res["returncode"] != 0:
                return {
                    "workload_id": workload_id,
                    "size_class": "batch",
                    "operation": "small_jpeg_to_webp_320w",
                    "status": "failed",
                    "unavailable_reason": f"batch item {src.name} failed: {res['stderr_tail'][-200:]}",
                    "fixture_kind": batch_info.get("fixture_kind"),
                    "metrics": {},
                }
            if res["rss_bytes"] is not None:
                peak_rss_bytes = max(peak_rss_bytes, int(res["rss_bytes"]))
        elapsed_s = time.monotonic() - start
        if rep < 0:
            continue
        wall_samples_ms.append(round(elapsed_s * 1000.0, 3))
        if elapsed_s > 0:
            throughputs.append(len(files) / elapsed_s)

    throughput_median = round(statistics.median(throughputs), 3) if throughputs else None
    peak_rss_mib = round(peak_rss_bytes / (1024.0 * 1024.0), 3) if peak_rss_bytes > 0 else None
    return {
        "workload_id": workload_id,
        "size_class": "batch",
        "operation": "small_jpeg_to_webp_320w",
        "status": "ok",
        "unavailable_reason": None,
        "fixture_kind": batch_info.get("fixture_kind"),
        "batch_image_count": len(files),
        "metrics": {
            "single_image_p50_ms": None,
            "single_image_p95_ms": None,
            "batch_throughput_img_s": throughput_median,
            "peak_rss_mib": peak_rss_mib,
            "quality_scores": None,
        },
        "samples_ms": wall_samples_ms,
    }


def run_benchmarks(
    *,
    cli: Optional[Path],
    repo_root: Path,
    corpus_dir: Optional[Path],
    batch_dir: Optional[Path],
    size_classes: Sequence[str],
    reps: int,
    warmups: int,
    avif_enabled: bool,
    prepare_synthetic: bool,
    batch_count: int,
    dry_run: bool,
    hardware_class_override: Optional[str],
    environment_label: Optional[str],
    run_id: Optional[str] = None,
) -> dict[str, Any]:
    """Execute bounded benchmarks (or dry-run probe) and return a source-bound run JSON."""
    env_info = detect_host_capabilities(
        hardware_class_override=hardware_class_override,
        environment_label=environment_label,
        repo_root=repo_root,
    )
    timestamp = utc_now_iso()
    hw_class = env_info["hardware_class"]
    resolved_run_id = (
        run_id
        or os.environ.get("GITHUB_RUN_ID")
        and f"gha-{os.environ['GITHUB_RUN_ID']}-{os.environ.get('GITHUB_RUN_ATTEMPT', '1')}-{hw_class}"
        or f"local-{timestamp.replace(':', '')}-{hw_class}"
    )

    hw_inventory: dict[str, str] = {}
    for cls in HARDWARE_CLASSES:
        if cls == hw_class:
            hw_inventory[cls] = env_info["availability"]
        else:
            hw_inventory[cls] = "unavailable"

    workloads: list[dict[str, Any]] = []
    cli_sha256: Optional[str] = None

    avif_disabled_reason = (
        "avif-write is not supported on linux-arm64-neoverse (ADR-0026)"
        if hw_class == "linux-arm64-neoverse"
        else "avif-write disabled by --no-avif"
    )

    if dry_run or cli is None or not cli.exists():
        reason = (
            "dry-run mode: ISA capabilities recorded without executing workloads"
            if dry_run
            else f"CLI binary unavailable ({cli})"
        )
        for size_class in SIZE_CLASSES:
            workloads.append(
                {
                    "workload_id": f"{size_class}/jpeg_to_webp_resize",
                    "size_class": size_class,
                    "operation": "jpeg_to_webp_resize",
                    "status": "unavailable",
                    "unavailable_reason": reason,
                    "fixture_kind": None,
                    "metrics": {
                        "single_image_p50_ms": None,
                        "single_image_p95_ms": None,
                        "batch_throughput_img_s": None,
                        "peak_rss_mib": None,
                        "quality_scores": None,
                    },
                }
            )
            workloads.append(
                {
                    "workload_id": f"{size_class}/jpeg_to_avif_resize",
                    "size_class": size_class,
                    "operation": "jpeg_to_avif_resize",
                    "status": "unavailable",
                    "unavailable_reason": (
                        avif_disabled_reason if not avif_enabled else reason
                    ),
                    "fixture_kind": None,
                    "metrics": {
                        "single_image_p50_ms": None,
                        "single_image_p95_ms": None,
                        "batch_throughput_img_s": None,
                        "peak_rss_mib": None,
                        "quality_scores": None,
                    },
                }
            )
        workloads.append(
            {
                "workload_id": "batch/small_jpeg_to_webp_320w",
                "size_class": "batch",
                "operation": "small_jpeg_to_webp_320w",
                "status": "unavailable",
                "unavailable_reason": reason,
                "fixture_kind": None,
                "metrics": {
                    "single_image_p50_ms": None,
                    "single_image_p95_ms": None,
                    "batch_throughput_img_s": None,
                    "peak_rss_mib": None,
                    "quality_scores": None,
                },
            }
        )
    else:
        cli_sha256 = sha256_file(cli)
        with tempfile.TemporaryDirectory(prefix="ferrisma-bench-history-") as tmp:
            work_dir = Path(tmp)
            fixtures, batch_info = resolve_fixtures(
                repo_root=repo_root,
                corpus_dir=corpus_dir,
                work_dir=work_dir,
                size_classes=size_classes,
                prepare_synthetic=prepare_synthetic,
                batch_dir=batch_dir,
                batch_count=batch_count,
            )

            for size_class in SIZE_CLASSES:
                fix = fixtures[size_class]
                target_w, target_h = (640, 427) if size_class == "1mp" else (1600, 1067)

                if fix["status"] != "ready":
                    for op in ("jpeg_to_webp_resize", "jpeg_to_avif_resize"):
                        op_reason = fix["reason"]
                        if op == "jpeg_to_avif_resize" and not avif_enabled:
                            op_reason = f"{avif_disabled_reason}; {op_reason}"
                        workloads.append(
                            {
                                "workload_id": f"{size_class}/{op}",
                                "size_class": size_class,
                                "operation": op,
                                "status": "unavailable",
                                "unavailable_reason": op_reason,
                                "fixture_kind": None,
                                "metrics": {
                                    "single_image_p50_ms": None,
                                    "single_image_p95_ms": None,
                                    "batch_throughput_img_s": None,
                                    "peak_rss_mib": None,
                                    "quality_scores": None,
                                },
                            }
                        )
                    continue

                # WebP resize runs on all three hardware classes.
                workloads.append(
                    _benchmark_single_workload(
                        cli=cli,
                        fixture=fix,
                        size_class=size_class,
                        operation="jpeg_to_webp_resize",
                        output_ext="webp",
                        extra_args=("--webp-quality=75", "--transform-threads=0", "--encoder-threads=1"),
                        work_dir=work_dir,
                        reps=reps,
                        warmups=warmups,
                        target_width=target_w,
                        target_height=target_h,
                    )
                )

                # AVIF resize runs on macos-arm64 and linux-x86_64 (not linux-arm64 under ADR-0026).
                if avif_enabled:
                    workloads.append(
                        _benchmark_single_workload(
                            cli=cli,
                            fixture=fix,
                            size_class=size_class,
                            operation="jpeg_to_avif_resize",
                            output_ext="avif",
                            extra_args=(
                                "--avif-quality=80",
                                "--avif-speed=8",
                                "--transform-threads=0",
                                "--encoder-threads=0",
                            ),
                            work_dir=work_dir,
                            reps=reps,
                            warmups=warmups,
                            target_width=target_w,
                            target_height=target_h,
                        )
                    )
                else:
                    workloads.append(
                        {
                            "workload_id": f"{size_class}/jpeg_to_avif_resize",
                            "size_class": size_class,
                            "operation": "jpeg_to_avif_resize",
                            "status": "unavailable",
                            "unavailable_reason": avif_disabled_reason,
                            "fixture_kind": fix.get("fixture_kind"),
                            "input_path": str(fix["path"]),
                            "input_sha256": fix.get("sha256"),
                            "metrics": {
                                "single_image_p50_ms": None,
                                "single_image_p95_ms": None,
                                "batch_throughput_img_s": None,
                                "peak_rss_mib": None,
                                "quality_scores": None,
                            },
                        }
                    )

            workloads.append(
                _benchmark_batch_workload(
                    cli=cli,
                    batch_info=batch_info,
                    work_dir=work_dir,
                    reps=reps,
                    warmups=warmups,
                )
            )

    return {
        "schema_version": SCHEMA_VERSION,
        "run_id": resolved_run_id,
        "timestamp_utc": timestamp,
        "commit_sha": env_info["commit_sha"],
        "git_branch": env_info["git_branch"],
        "git_dirty": env_info["git_dirty"],
        "hardware_class": hw_class,
        "availability": "dry_run" if dry_run else env_info["availability"],
        "host": env_info["host"],
        "benchmark_config": {
            "reps": reps,
            "warmups": warmups,
            "size_classes_requested": list(size_classes),
            "cli_path": str(cli) if cli else None,
            "cli_sha256": cli_sha256,
            "avif_enabled": avif_enabled,
            "dry_run": dry_run,
        },
        "workloads": workloads,
        "hardware_class_inventory": hw_inventory,
    }


# ---------------------------------------------------------------------------
# Markdown rendering
# ---------------------------------------------------------------------------


def _format_isa_summary(host: Mapping[str, Any]) -> str:
    isa = host.get("isa") or {}
    enabled = [k for k in CORE_ISA_FLAGS if isa.get(k)]
    extra = [
        k for k in sorted(isa.keys())
        if k not in CORE_ISA_FLAGS and isa.get(k)
    ]
    parts = enabled + extra
    isa_text = ", ".join(parts) if parts else "scalar-only"
    avx512 = "yes" if isa.get("avx512f") else "no"
    return (
        f"{isa_text} (v1.0 scope: `{host.get('v1_simd_scope', 'unknown')}`; "
        f"AVX-512 detected: `{avx512}` via `{host.get('isa_detection_source', 'unknown')}`)"
    )


def _fmt_num(value: Optional[float], unit: str = "") -> str:
    if value is None:
        return "n/a"
    return f"{value:.2f}{unit}"


def _fmt_pct(value: Optional[float]) -> str:
    if value is None:
        return "n/a"
    return f"{value:+.2f}%"


def render_evaluation_markdown(
    evaluation: Mapping[str, Any],
    current_run: Mapping[str, Any],
    *,
    gate_mode: str = "report",
) -> str:
    """Render a GitHub Step Summary Markdown report for one hardware class."""
    host = current_run.get("host") or {}
    hw_class = current_run.get("hardware_class", "unknown")
    availability = current_run.get("availability", "unknown")
    commit = str(current_run.get("commit_sha", "unknown"))[:12]

    lines: list[str] = [
        f"## Benchmark History & Regression Report — `{hw_class}`",
        "",
        f"- **Availability:** `{availability}` | **Gate mode:** `{gate_mode}` (ADR-0041 section 6: reporting by default)",
        f"- **Commit:** `{commit}` | **Toolchain:** `{host.get('rust_toolchain', 'unknown')}`",
        f"- **Host:** `{host.get('cpu_model', 'unknown')}` "
        f"({host.get('physical_cores', '?')}P/{host.get('logical_cores', '?')}L cores, "
        f"{host.get('os_version', host.get('os_name', 'unknown'))})",
        f"- **ISA capabilities:** {_format_isa_summary(host)}",
    ]

    if evaluation.get("mode") == "paired":
        lines.append(
            f"- **Comparison mode:** paired (`base={str(evaluation.get('base_commit_sha', 'unknown'))[:12]}` "
            f"vs `head={str(evaluation.get('head_commit_sha', 'unknown'))[:12]}`)"
        )
        if evaluation.get("incomparable_host"):
            lines.append(f"- **WARNING:** {evaluation.get('reason')}")
    else:
        lines.append(
            f"- **Matching history runs on `(hardware_class, cpu_model)`:** "
            f"{evaluation.get('matching_history_runs', 0)} "
            f"(calibrated metrics: {evaluation.get('calibrated_metrics', 0)}, "
            f"uncalibrated: {evaluation.get('uncalibrated_metrics', 0)})"
        )
        other_cpus = evaluation.get("other_cpu_models_in_class") or []
        if other_cpus:
            lines.append(
                f"- **Note:** Excluded history from other CPU models in `{hw_class}`: "
                + ", ".join(f"`{c}`" for c in other_cpus)
            )

    verdict_banner = (
        f"PASS (0 calibrated regressions)"
        if evaluation.get("passed")
        else f"REGRESSION ({evaluation.get('regression_count', 0)} calibrated regression(s) detected)"
    )
    lines.extend(["", f"**Verdict:** {verdict_banner}", ""])

    lines.extend(
        [
            "| Workload | Metric | Current | Baseline Median | Delta | Noise Floor | Threshold | Status |",
            "| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |",
        ]
    )

    for comp in evaluation.get("comparisons", []):
        wid = comp.get("workload_id", "unknown")
        metric = comp.get("metric")
        status = comp.get("status", "unknown")
        if metric is None:
            reason = comp.get("reason") or status
            lines.append(f"| `{wid}` | — | — | — | — | — | — | `{status}` ({reason}) |")
            continue

        unit = (
            " ms"
            if metric.endswith("_ms")
            else " MiB"
            if metric.endswith("_mib")
            else " img/s"
            if metric.endswith("_img_s")
            else ""
        )
        status_label = {
            "ok": "OK",
            "improved": "IMPROVED",
            "regression": "REGRESSION",
            "insufficient_history": f"UNCALIBRATED ({comp.get('history_samples', 0)}/{comp.get('min_history_runs', 5)})",
        }.get(status, status)

        noise_str = (
            f"{comp['noise_floor_pct']:.2f}%"
            if comp.get("noise_floor_pct") is not None
            else "n/a"
        )
        thresh_str = (
            f"±{comp['effective_threshold_pct']:.2f}%"
            if comp.get("effective_threshold_pct") is not None
            else "n/a"
        )

        lines.append(
            f"| `{wid}` | `{metric}` | {_fmt_num(comp.get('current'), unit)} | "
            f"{_fmt_num(comp.get('baseline_median'), unit)} | {_fmt_pct(comp.get('delta_pct'))} | "
            f"{noise_str} | {thresh_str} | {status_label} |"
        )

    lines.append("")
    return "\n".join(lines)


def render_multi_hardware_markdown(
    runs: Sequence[Mapping[str, Any]],
    evaluations: Optional[Mapping[str, Mapping[str, Any]]] = None,
) -> str:
    """Render a cross-hardware-class summary explicitly labeling unavailable classes."""
    by_class: dict[str, Mapping[str, Any]] = {}
    for run in runs:
        cls = str(run.get("hardware_class", "unknown"))
        by_class[cls] = run

    lines = [
        "# Ferrisma Three-Hardware-Class Benchmark Summary",
        "",
        "| Hardware Class | Status / Availability | CPU Model | Cores (P/L) | AVX2 | AVX-512 | NEON | DotProd | I8MM | v1.0 SIMD Scope | Regressions |",
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |",
    ]

    for cls in HARDWARE_CLASSES:
        run = by_class.get(cls)
        if run is None:
            lines.append(
                f"| `{cls}` | `unavailable` | — | — | — | — | — | — | — | — | n/a |"
            )
            continue
        host = run.get("host") or {}
        isa = host.get("isa") or {}
        eval_entry = (evaluations or {}).get(cls)
        if eval_entry is None:
            reg_str = "not evaluated"
        elif eval_entry.get("regression_count", 0) > 0:
            reg_str = f"REGRESSION ({eval_entry['regression_count']})"
        elif eval_entry.get("calibrated_metrics", 0) == 0:
            reg_str = f"uncalibrated ({eval_entry.get('matching_history_runs', 0)} runs)"
        else:
            reg_str = "0 (OK)"

        def _yn(flag: str) -> str:
            return "yes" if isa.get(flag) else "no"

        cores = f"{host.get('physical_cores', '?')}/{host.get('logical_cores', '?')}"
        lines.append(
            f"| `{cls}` | `{run.get('availability', 'unknown')}` | "
            f"`{host.get('cpu_model', 'unknown')}` | {cores} | "
            f"{_yn('avx2')} | {_yn('avx512f')} | {_yn('neon')} | "
            f"{_yn('dotprod')} | {_yn('i8mm')} | "
            f"`{host.get('v1_simd_scope', 'unknown')}` | {reg_str} |"
        )

    lines.extend(
        [
            "",
            "_Note: ISA extensions (including AVX-512) are detected directly from `/proc/cpuinfo` "
            "(Linux) or `sysctl` (macOS), never inferred from runner names. Per ADR-0041 section 6, "
            "performance runs in reporting mode by default until hosted noise floors are calibrated._",
            "",
        ]
    )
    return "\n".join(lines)


def _write_step_summary(markdown: str, summary_path: Optional[str]) -> None:
    if not summary_path:
        return
    target = Path(summary_path)
    target.parent.mkdir(parents=True, exist_ok=True)
    with target.open("a", encoding="utf-8") as handle:
        handle.write(markdown)
        if not markdown.endswith("\n"):
            handle.write("\n")


# ---------------------------------------------------------------------------
# CLI entrypoint
# ---------------------------------------------------------------------------


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Ferrisma benchmark history and noise-calibrated regression gate."
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_detect = sub.add_parser("detect", help="Print runtime ISA and host capabilities JSON.")
    p_detect.add_argument("--hardware-class", default=None)
    p_detect.add_argument("--environment-label", default=None)
    p_detect.add_argument("--output", type=Path, default=None)

    p_run = sub.add_parser("run", help="Run bounded benchmarks and write source-bound JSON.")
    p_run.add_argument("--cli", type=Path, default=None, help="Path to release ferrisma/cli_subset binary")
    p_run.add_argument("--corpus-dir", type=Path, default=None)
    p_run.add_argument("--batch-dir", type=Path, default=None)
    p_run.add_argument("--size-classes", default="1mp,12mp,24mp,48mp")
    p_run.add_argument("--reps", type=int, default=5)
    p_run.add_argument("--warmups", type=int, default=1)
    p_run.add_argument("--batch-count", type=int, default=16)
    p_run.add_argument("--avif", dest="avif", action="store_true", default=None)
    p_run.add_argument("--no-avif", dest="avif", action="store_false")
    p_run.add_argument("--prepare-synthetic", action="store_true")
    p_run.add_argument("--dry-run", action="store_true")
    p_run.add_argument("--hardware-class", default=None)
    p_run.add_argument("--environment-label", default=None)
    p_run.add_argument("--run-id", default=None)
    p_run.add_argument("--output", type=Path, required=True)
    p_run.add_argument("--markdown", type=Path, default=None)
    p_run.add_argument("--step-summary", default=None)

    p_record = sub.add_parser("record", help="Append a run JSON into a history store.")
    p_record.add_argument("--history", type=Path, required=True)
    p_record.add_argument("--run", type=Path, required=True)
    p_record.add_argument("--max-entries", type=int, default=200)

    p_eval = sub.add_parser(
        "evaluate",
        help="Evaluate a run against rolling history or a paired base run.",
    )
    p_eval.add_argument("--run", type=Path, required=True, help="Current/head run JSON")
    p_eval.add_argument("--history", type=Path, default=None, help="History JSONL/JSON path")
    p_eval.add_argument("--paired", action="store_true", help="Paired base-vs-head comparison mode")
    p_eval.add_argument("--base", type=Path, default=None, help="Base run JSON for --paired mode")
    p_eval.add_argument("--append-history", action="store_true", help="Append --run to --history after evaluation")
    p_eval.add_argument("--max-entries", type=int, default=200)
    p_eval.add_argument("--window", type=int, default=20)
    p_eval.add_argument("--min-history-runs", type=int, default=5)
    p_eval.add_argument("--min-threshold-pct", type=float, default=10.0)
    p_eval.add_argument("--rss-min-threshold-pct", type=float, default=10.0)
    p_eval.add_argument("--noise-multiplier", type=float, default=3.0)
    p_eval.add_argument("--gate-mode", choices=("report", "enforce"), default="report")
    p_eval.add_argument("--json-out", type=Path, default=None)
    p_eval.add_argument("--markdown", type=Path, default=None)
    p_eval.add_argument("--step-summary", default=None)

    p_report = sub.add_parser(
        "report",
        help="Render a multi-hardware-class Markdown summary across run artifacts.",
    )
    p_report.add_argument("--runs", type=Path, nargs="*", default=[])
    p_report.add_argument("--evaluations", type=Path, nargs="*", default=[])
    p_report.add_argument("--markdown", type=Path, default=None)
    p_report.add_argument("--step-summary", default=None)

    return parser


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = _build_parser()
    args = parser.parse_args(argv)
    repo_root = Path(__file__).resolve().parents[2]

    if args.command == "detect":
        info = detect_host_capabilities(
            hardware_class_override=args.hardware_class,
            environment_label=args.environment_label,
            repo_root=repo_root,
        )
        encoded = json.dumps(info, indent=2) + "\n"
        if args.output:
            args.output.parent.mkdir(parents=True, exist_ok=True)
            args.output.write_text(encoded, encoding="utf-8")
        print(encoded, end="")
        return 0

    if args.command == "run":
        size_classes = [s.strip() for s in args.size_classes.split(",") if s.strip()]
        if args.avif is None:
            hw_guess = args.hardware_class or classify_hardware_class(
                platform.system(), platform.machine()
            )
            avif_enabled = hw_guess != "linux-arm64-neoverse"
        else:
            avif_enabled = args.avif

        record = run_benchmarks(
            cli=args.cli,
            repo_root=repo_root,
            corpus_dir=args.corpus_dir,
            batch_dir=args.batch_dir,
            size_classes=size_classes,
            reps=args.reps,
            warmups=args.warmups,
            avif_enabled=avif_enabled,
            prepare_synthetic=args.prepare_synthetic,
            batch_count=args.batch_count,
            dry_run=args.dry_run,
            hardware_class_override=args.hardware_class,
            environment_label=args.environment_label,
            run_id=args.run_id,
        )
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")

        md = render_multi_hardware_markdown([record])
        if args.markdown:
            args.markdown.parent.mkdir(parents=True, exist_ok=True)
            args.markdown.write_text(md, encoding="utf-8")
        _write_step_summary(md, args.step_summary)
        return 0

    if args.command == "record":
        run_record = json.loads(args.run.read_text(encoding="utf-8"))
        updated = append_history(args.history, run_record, max_entries=args.max_entries)
        print(f"recorded run {run_record.get('run_id')} ({len(updated)} total entries in {args.history})")
        return 0

    if args.command == "evaluate":
        current_run = json.loads(args.run.read_text(encoding="utf-8"))
        if args.paired:
            if not args.base:
                parser.error("--paired requires --base BASE_RUN.json")
            base_run = json.loads(args.base.read_text(encoding="utf-8"))
            evaluation = evaluate_paired(
                base_run,
                current_run,
                min_threshold_pct=args.min_threshold_pct,
                rss_min_threshold_pct=args.rss_min_threshold_pct,
                noise_multiplier=args.noise_multiplier,
            )
        else:
            history_runs = load_history(args.history) if args.history else []
            evaluation = evaluate_against_history(
                current_run,
                history_runs,
                window=args.window,
                min_history_runs=args.min_history_runs,
                min_threshold_pct=args.min_threshold_pct,
                rss_min_threshold_pct=args.rss_min_threshold_pct,
                noise_multiplier=args.noise_multiplier,
            )
            if args.append_history and args.history:
                append_history(args.history, current_run, max_entries=args.max_entries)

        if args.json_out:
            args.json_out.parent.mkdir(parents=True, exist_ok=True)
            args.json_out.write_text(json.dumps(evaluation, indent=2) + "\n", encoding="utf-8")

        md = render_evaluation_markdown(evaluation, current_run, gate_mode=args.gate_mode)
        if args.markdown:
            args.markdown.parent.mkdir(parents=True, exist_ok=True)
            args.markdown.write_text(md, encoding="utf-8")
        _write_step_summary(md, args.step_summary)
        print(md)

        if args.gate_mode == "enforce" and not evaluation.get("passed", True):
            return 1
        return 0

    if args.command == "report":
        runs = [json.loads(p.read_text(encoding="utf-8")) for p in args.runs if p.exists()]
        eval_map: dict[str, dict[str, Any]] = {}
        for ep in args.evaluations:
            if not ep.exists():
                continue
            ev = json.loads(ep.read_text(encoding="utf-8"))
            cls = ev.get("hardware_class")
            if cls:
                eval_map[str(cls)] = ev
        md = render_multi_hardware_markdown(runs, eval_map)
        if args.markdown:
            args.markdown.parent.mkdir(parents=True, exist_ok=True)
            args.markdown.write_text(md, encoding="utf-8")
        _write_step_summary(md, args.step_summary)
        print(md)
        return 0

    return 2


if __name__ == "__main__":
    raise SystemExit(main())
