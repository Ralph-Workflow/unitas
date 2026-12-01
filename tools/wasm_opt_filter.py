#!/usr/bin/env python3
from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

DROP_ENABLE_FLAGS = frozenset(
    {
        "--enable-bulk-memory-opt",
        "--enable-call-indirect-overlong",
    }
)
WASM_OPT_NAME = "wasm-opt"
REAL_WASM_OPT_ENV = "UNITAS_REAL_WASM_OPT"
MISSING_REAL_EXIT = 127


def filter_args(argv: list[str]) -> list[str]:
    return [arg for arg in argv if arg not in DROP_ENABLE_FLAGS]


def resolve_real_wasm_opt(env: dict[str, str] | None = None) -> Path:
    values = os.environ if env is None else env
    override = values.get(REAL_WASM_OPT_ENV)
    if override:
        return Path(override)
    sys.stderr.write(
        "wasm_opt_filter: set UNITAS_REAL_WASM_OPT to the .NET Emscripten wasm-opt path\n"
    )
    raise SystemExit(MISSING_REAL_EXIT)


def prepare_binaryen_compat(
    compat_root: Path,
    real_bin: Path,
    wrapper: Path,
) -> Path:
    compat_bin = compat_root / "bin"
    compat_bin.mkdir(parents=True, exist_ok=True)
    wrapper = wrapper.resolve()
    wrapper.chmod(wrapper.stat().st_mode | 0o111)
    real_bin = real_bin.resolve()
    for entry in sorted(real_bin.iterdir()):
        dest = compat_bin / entry.name
        if dest.is_symlink() or dest.exists():
            dest.unlink()
        if entry.name == WASM_OPT_NAME:
            dest.symlink_to(wrapper)
        else:
            dest.symlink_to(entry)
    return compat_root.resolve()


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    real = resolve_real_wasm_opt()
    if not real.is_file():
        sys.stderr.write(f"wasm_opt_filter: real wasm-opt not found: {real}\n")
        return MISSING_REAL_EXIT
    filtered = filter_args(args)
    completed = subprocess.run([str(real), *filtered], check=False)
    return completed.returncode


if __name__ == "__main__":
    raise SystemExit(main())
