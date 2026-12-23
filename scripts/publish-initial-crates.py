#!/usr/bin/env python3
"""Rehearse or manually publish the Ferrisma crates.io dependency chain."""

from __future__ import annotations

import argparse
import hashlib
import io
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
from urllib.error import HTTPError
from urllib.request import Request, urlopen


ROOT = Path(__file__).resolve().parent.parent
CRATES = (
    "ferrisma-simd",
    "ferrisma-sharpyuv",
    "ferrisma-kernels",
    "ferrisma-png",
    "ferrisma-libjpeg-turbo",
    "ferrisma-jpeg-enc",
    "ferrisma-libjxl",
    "ferrisma-libaom",
    "ferrisma-dav1d-kernels",
    "ferrisma-dav1d",
    "ferrisma-libwebp",
    "ferrisma-libavif-sharpyuv",
    "ferrisma-libavif",
    "ferrisma-avif-read",
    "ferrisma-avif-write",
    "ferrisma-jxl-decoder",
    "ferrisma-jxl-encoder",
    "ferrisma",
)
MAX_CRATE_BYTES = 10 * 1024 * 1024
REGISTRY_ARGS = ("--locked", "--registry", "crates-io")


def run(*args: str, cwd: Path = ROOT, capture: bool = False) -> str:
    result = subprocess.run(
        args, cwd=cwd, check=True, text=True,
        stdout=subprocess.PIPE if capture else None,
    )
    return result.stdout or ""


def validate_workspace(expected_version: str | None) -> str:
    data = json.loads(run(
        "cargo", "metadata", "--offline", "--locked", "--no-deps",
        "--format-version", "1", capture=True,
    ))
    packages = {package["name"]: package for package in data["packages"]}
    missing = sorted(set(CRATES) - packages.keys())
    if missing:
        raise RuntimeError(f"Release crates missing from the workspace: {', '.join(missing)}")
    version = expected_version or packages["ferrisma"]["version"]
    wrong_registry = [name for name in CRATES if packages[name]["publish"] != ["crates-io"]]
    if wrong_registry:
        raise RuntimeError(
            'Release manifests must set publish = ["crates-io"]. '
            f"Check out the Ferrisma {version} release commit. Affected crates: {', '.join(wrong_registry)}"
        )
    unexpected = sorted(
        name for name, package in packages.items() if name not in CRATES and package["publish"] != []
    )
    if unexpected:
        raise RuntimeError(f"Crates outside the release set allow publication: {', '.join(unexpected)}")

    earlier = set()
    for name in CRATES:
        package = packages[name]
        if package["version"] != version:
            raise RuntimeError(f"{name} is {package['version']}; the release version must be {version}")
        for dependency in package["dependencies"]:
            if not dependency.get("path") or (dependency["kind"] == "dev" and dependency["req"] == "*"):
                continue
            if dependency["name"] not in earlier:
                raise RuntimeError(f"{name} needs {dependency['name']} earlier in the publish order")
        earlier.add(name)
    return version


def verify_packages(version: str, publish: bool) -> None:
    with tempfile.TemporaryDirectory(prefix="ferrisma-release-") as temp:
        staging = Path(temp)
        selection = [arg for name in CRATES for arg in ("-p", name)]
        # Cargo's temporary registry can fail verification with "no hash listed"
        # for unpublished dependencies. Build the actual archives in isolation.
        run(
            "cargo", "package", *REGISTRY_ARGS, "--no-verify",
            "--target-dir", temp, *([] if publish else ["--allow-dirty"]), *selection,
        )
        for name in CRATES:
            archive = staging / "package" / f"{name}-{version}.crate"
            size = archive.stat().st_size
            if size > MAX_CRATE_BYTES:
                raise RuntimeError(f"{name} is {size:,} bytes, above the crates.io upload limit")
            print(f"{name} {version}: {size:,} bytes", flush=True)
            # These archives were generated from this checkout by Cargo.
            run("tar", "-xzf", str(archive), cwd=staging)

        shutil.copyfile(ROOT / "rust-toolchain.toml", staging / "rust-toolchain.toml")
        engine = staging / f"ferrisma-{version}"
        # Every internal crate must resolve to its packaged sources.
        with (engine / "Cargo.toml").open("a", encoding="utf-8") as manifest:
            manifest.write("\n[patch.crates-io]\n")
            for name in CRATES[:-1]:
                manifest.write(f'{name} = {{ path = "../{name}-{version}" }}\n')
        run(
            "cargo", "run", "--features", "cli", "--bin", "ferrisma",
            "--target-dir", str(ROOT / "target" / "initial-release-build"), "--", "--version",
            cwd=engine,
        )


def download(url: str) -> bytes:
    request = Request(url, headers={
        "User-Agent": "ferrisma-initial-release (https://github.com/sebastian-software/ferrisma)",
        "Cache-Control": "no-cache",
    })
    with urlopen(request, timeout=30) as response:
        return response.read()


def index_versions(name: str) -> dict:
    try:
        content = download(f"https://index.crates.io/{name[:2]}/{name[2:4]}/{name}")
    except HTTPError as error:
        if error.code == 404:
            return {}
        raise
    return {record["vers"]: record for record in map(json.loads, content.splitlines())}


def verify_uploaded(name: str, version: str, record: dict, sha: str) -> None:
    label = f"{name}-{version}"
    if record["yanked"]:
        raise RuntimeError(f"{label} is yanked on crates.io")
    archive = download(f"https://static.crates.io/crates/{name}/{label}.crate")
    if hashlib.sha256(archive).hexdigest() != record["cksum"]:
        raise RuntimeError(f"Registry checksum mismatch for {label}")
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as package:
        member = package.extractfile(f"{label}/.cargo_vcs_info.json")
        git = json.load(member)["git"] if member is not None else {}
    if git.get("sha1") != sha or git.get("dirty"):
        raise RuntimeError(f"{label} was published from a different checkout than {sha}")


def pending_crates(version: str, sha: str) -> list[str]:
    pending = []
    for name in CRATES:
        versions = index_versions(name)
        if version in versions:
            verify_uploaded(name, version, versions[version], sha)
            print(f"Already published from {sha[:12]}: {name} {version}", flush=True)
        else:
            pending.append(name)
    return pending


def clean_head() -> str:
    if run("git", "status", "--porcelain", "--untracked-files=all", capture=True):
        raise RuntimeError("Publish from a clean checkout of the reviewed release commit")
    return run("git", "rev-parse", "HEAD", capture=True).strip()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--version",
        help="Require this shared workspace version (default: ferrisma package version)",
    )
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--dry-run", action="store_true", help="Build and check all packages (default)")
    mode.add_argument("--publish", action="store_true", help="Upload the release using Cargo credentials")
    args = parser.parse_args()

    sha = clean_head() if args.publish else None
    version = validate_workspace(args.version)
    pending = pending_crates(version, sha) if sha is not None else []
    if sha is not None and not pending:
        print(f"All {len(CRATES)} crates at {version} are already on crates.io from {sha}.")
        return

    verify_packages(version, args.publish)
    if sha is None:
        print(f"Dry run passed for all {len(CRATES)} crates at {version}.")
        return

    for name in pending:
        if clean_head() != sha:
            raise RuntimeError("The release checkout changed during publication")
        print(f"Publishing {name} {version} from {sha[:12]}", flush=True)
        try:
            features = ["--features", "cli"] if name == "ferrisma" else []
            run("cargo", "publish", *REGISTRY_ARGS, "-p", name, *features)
        except subprocess.CalledProcessError as error:
            raise RuntimeError(
                f"Cargo stopped at {name}. Resolve the error above and rerun --publish from {sha}."
            ) from error
        record = index_versions(name).get(version)
        if record is None:
            raise RuntimeError(f"{name} is not indexed yet. Rerun --publish from {sha} once it is visible.")
        verify_uploaded(name, version, record, sha)
    print(f"All {len(CRATES)} crates at {version} are on crates.io from {sha}.")


if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, OSError, subprocess.CalledProcessError, tarfile.TarError, ValueError, KeyError) as error:
        sys.exit(f"Ferrisma release stopped: {error}")
