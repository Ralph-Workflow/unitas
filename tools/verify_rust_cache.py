from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
from pathlib import Path

GATE_CACHE_ROOT = Path.home() / ".cache" / "unitas"
WORKTREE_CACHE_KEY_LEN = 12
RUNTIME_CDYLIB_PACKAGE = "unitas-runtime"
RUNTIME_CDYLIB_FEATURES = "device"
RUNTIME_CDYLIB_FILENAMES = (
    "libunitas_runtime.dylib",
    "libunitas_runtime.so",
    "unitas_runtime.dll",
)


def ensure_cache_dir(path: Path) -> Path:
    """Create the cache directory, repairing a symlink whose target no longer exists.

    The gate cache root can be a symlink into a volume that was remounted or
    pruned; `Path.mkdir(exist_ok=True)` fails on such a broken link because the
    link itself exists while the directory behind it does not.
    """
    if path.is_symlink() and not path.exists():
        target = Path(os.readlink(path))
        if not target.is_absolute():
            target = path.parent / target
        target.mkdir(parents=True, exist_ok=True)
        return target
    path.mkdir(parents=True, exist_ok=True)
    return path


def worktree_cache_key(root: Path) -> str:
    resolved = root.resolve()
    digest = hashlib.sha256(str(resolved).encode("utf-8")).hexdigest()
    return digest[:WORKTREE_CACHE_KEY_LEN]


def rust_test_cache_dir(root: Path) -> Path:
    return GATE_CACHE_ROOT / f"test-rs-{worktree_cache_key(root)}"


def rust_test_stage_cache_dir(root: Path) -> Path:
    return GATE_CACHE_ROOT / f"rust-test-stage-{worktree_cache_key(root)}"


def replace_stale_runtime_cdylib_from_deps(target_dir: Path) -> bool:
    replaced = False
    for profile in ("debug", "release"):
        profile_dir = target_dir / profile
        deps_dir = profile_dir / "deps"
        for name in RUNTIME_CDYLIB_FILENAMES:
            deps_path = deps_dir / name
            top_path = profile_dir / name
            if not deps_path.is_file():
                continue
            deps_stat = deps_path.stat()
            top_stat = top_path.stat() if top_path.is_file() else None
            if top_stat is not None and top_stat.st_mtime >= deps_stat.st_mtime:
                continue
            profile_dir.mkdir(parents=True, exist_ok=True)
            if top_path.exists() or top_path.is_symlink():
                top_path.unlink()
            try:
                os.link(deps_path, top_path)
            except OSError:
                shutil.copy2(deps_path, top_path)
            replaced = True
    return replaced


def package_dir_belongs_to_repo(package_dir: str, root: Path) -> bool:
    repo = root.resolve()
    try:
        Path(package_dir).resolve().relative_to(repo)
    except ValueError:
        return False
    return True


def parse_rust_test_binaries_manifest(path: Path, root: Path) -> list[tuple[str, str, str]] | None:
    if not path.is_file():
        return None
    try:
        payload = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    if not isinstance(payload, list) or not payload:
        return None
    binaries: list[tuple[str, str, str]] = []
    for item in payload:
        if not isinstance(item, dict):
            return None
        name = item.get("name")
        executable = item.get("executable")
        package_dir = item.get("package_dir")
        if not (
            isinstance(name, str) and isinstance(executable, str) and isinstance(package_dir, str)
        ):
            return None
        if not Path(executable).is_file() or not package_dir_belongs_to_repo(package_dir, root):
            continue
        binaries.append((name, executable, package_dir))
    return binaries or None


def refresh_runtime_cdylib(
    target_dir: Path,
    *,
    repo_root: Path,
    env: dict[str, str],
) -> int:
    ensure_cache_dir(target_dir)
    command = [
        "cargo",
        "build",
        "-p",
        RUNTIME_CDYLIB_PACKAGE,
        "--features",
        RUNTIME_CDYLIB_FEATURES,
        "--target-dir",
        str(target_dir),
    ]
    completed = subprocess.run(
        command,
        cwd=repo_root,
        check=False,
        env=env,
    )
    if completed.returncode != 0:
        return completed.returncode
    replace_stale_runtime_cdylib_from_deps(target_dir)
    return 0
