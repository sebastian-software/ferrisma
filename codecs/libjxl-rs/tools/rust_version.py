"""The crate's declared minimum Rust version, read via `cargo xtask lint`.

The audit tools build their "msrv" configuration with this toolchain and write
it into the `clippy.toml` they generate, so a change of the declaration needs
no edit here (the same source `check.py` uses for `--msrv`).
"""
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parent.parent


def rust_version():
    env = dict(os.environ)
    env.pop("RUSTUP_TOOLCHAIN", None)
    return subprocess.check_output(
        ["cargo", "run", "--locked", "-p", "ferrisma-xtask", "--", "lint", "--codec", "jxl", "--print-msrv"],
        cwd=ROOT,
        env=env,
        text=True,
    ).strip()


MSRV = rust_version()
