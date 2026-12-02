from __future__ import annotations

import contextlib
import fcntl
import hashlib
import json
import os
import platform
import re
import subprocess
import sys
from collections.abc import Callable, Iterator, Sequence
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
SECRETS_BASELINE = REPO_ROOT / ".secrets.baseline"
SECRET_SCAN_CACHE = REPO_ROOT / ".ruff_cache" / "secret_scan_cache.json"
SECRET_SCAN_CACHE_VERSION = 2
SECRET_SCAN_CHUNKS = 4
SECRET_SCAN_EXCLUDES = (
    r"^\.agent/",
    r"^\.cache/",
    r"^\.venv/",
    r"(^|/)venv/",
    r"^\.omo/",
    r"^\.opencode/",
    r"^\.mypy_cache/",
    r"^\.pytest_cache/",
    r"^\.ruff_cache/",
    r"^\.secrets\.baseline$",
    r"(^|/)target/",
    r"(^|/)target-[^/]+/",
    r"(^|/)Library/",
    r"^checkpoint\.json$",
    r"(^|/)bin/",
    r"(^|/)obj/",
    r"(^|/)__pycache__/",
)
PLAYER_BUNDLE_MANIFEST_FILENAME = "bundle.manifest"
FIRST_PARTY_SOURCE_ROOTS = (
    "bridge",
    "crates",
    "docs",
    "editor",
    "samples",
    "scripts",
    "tools",
)

ScanRunner = Callable[[Path, Sequence[str]], "tuple[dict[str, list[object]], str]"]


def secret_scan_files(root: Path = REPO_ROOT) -> list[str]:
    files: list[str] = []
    for walk_root, dirnames, filenames in os.walk(root):
        rel_dir = os.path.relpath(walk_root, root)
        prefix = "" if rel_dir == "." else rel_dir + "/"
        if (
            rel_dir != "."
            and PLAYER_BUNDLE_MANIFEST_FILENAME in filenames
            and not any(
                rel_dir == root or rel_dir.startswith(root + "/")
                for root in FIRST_PARTY_SOURCE_ROOTS
            )
        ):
            dirnames[:] = []
            continue
        dirnames[:] = [
            name
            for name in sorted(dirnames)
            if name != ".git"
            and not any(re.search(pattern, prefix + name + "/") for pattern in SECRET_SCAN_EXCLUDES)
        ]
        for filename in sorted(filenames):
            rel_file = prefix + filename
            if not any(re.search(pattern, rel_file) for pattern in SECRET_SCAN_EXCLUDES):
                files.append(rel_file)
    return files


def detect_secrets_version() -> str:
    command = ["detect-secrets", "--version"]
    try:
        completed = subprocess.run(
            command,
            cwd=REPO_ROOT,
            check=False,
            capture_output=True,
            text=True,
        )
    except OSError:
        return "detect-secrets:unavailable"
    if completed.returncode != 0:
        return "detect-secrets:unavailable"
    return completed.stdout.strip() or "detect-secrets:unknown"


def secret_scan_tool_id() -> str:
    return f"{detect_secrets_version()}|{sys.version}|{platform.platform()}"


def secret_scan_chunks(files: Sequence[str], count: int) -> list[list[str]]:
    chunks: list[list[str]] = [[] for _ in range(count)]
    loads = [0] * count
    for relative in files:
        index = loads.index(min(loads))
        chunks[index].append(relative)
        loads[index] += 1
    return [chunk for chunk in chunks if chunk]


def secret_finding_keys(results: object) -> set[tuple[str, str, str]]:
    keys: set[tuple[str, str, str]] = set()
    if not isinstance(results, dict):
        return keys
    for filename, findings in results.items():
        if not isinstance(findings, list):
            continue
        for finding in findings:
            if not isinstance(finding, dict):
                continue
            kind = str(finding.get("type", "unknown"))
            digest = str(finding.get("hashed_secret", ""))
            line = str(finding.get("line_number", ""))
            keys.add((str(filename), kind, digest or line))
    return keys


def secret_delta(baseline_results: object, scanned_results: object) -> list[str]:
    baseline_keys = secret_finding_keys(baseline_results)
    scanned_keys = secret_finding_keys(scanned_results)
    return [
        f"secret finding not in baseline: {key[0]} {key[1]}"
        for key in sorted(scanned_keys - baseline_keys)
    ]


def secret_file_digests(files: Sequence[str], root: Path = REPO_ROOT) -> dict[str, str]:
    digests: dict[str, str] = {}
    for rel_file in files:
        hasher = hashlib.sha256()
        with contextlib.suppress(OSError):
            hasher.update((root / rel_file).read_bytes())
        digests[rel_file] = hasher.hexdigest()
    return digests


def secret_scan_cache_state(
    files: Sequence[str], digests: dict[str, str], cached: object
) -> tuple[dict[str, list[object]], list[str]]:
    reusable: dict[str, list[object]] = {}
    dirty: list[str] = []
    entries = cached.get("files") if isinstance(cached, dict) else None
    if not isinstance(entries, dict):
        entries = {}
    for rel_file in files:
        entry = entries.get(rel_file)
        if (
            isinstance(entry, dict)
            and entry.get("digest") == digests.get(rel_file)
            and isinstance(entry.get("results"), list)
        ):
            reusable[rel_file] = list(entry["results"])
        else:
            dirty.append(rel_file)
    return reusable, dirty


def read_secret_scan_cache(cache: Path, tool: str) -> dict[str, object]:
    if not cache.exists():
        return {}
    with contextlib.suppress(OSError, json.JSONDecodeError):
        cached = json.loads(cache.read_text(encoding="utf-8"))
        if (
            isinstance(cached, dict)
            and cached.get("version") == SECRET_SCAN_CACHE_VERSION
            and cached.get("tool") == tool
        ):
            return cached
    return {}


def write_secret_scan_cache(
    cache: Path,
    tool: str,
    files: Sequence[str],
    digests: dict[str, str],
    results: dict[str, list[object]],
) -> None:
    payload = {
        "version": SECRET_SCAN_CACHE_VERSION,
        "tool": tool,
        "files": {
            name: {"digest": digests.get(name, ""), "results": list(results.get(name, []))}
            for name in files
        },
    }
    with contextlib.suppress(OSError):
        cache.parent.mkdir(parents=True, exist_ok=True)
        cache.write_text(json.dumps(payload), encoding="utf-8")


def run_detect_secrets_scan(
    root: Path, files: Sequence[str]
) -> tuple[dict[str, list[object]], str]:
    if not files:
        return {}, ""
    runs = [
        subprocess.Popen(
            command,
            cwd=root,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        for command in (
            ["detect-secrets", "scan", *chunk]
            for chunk in secret_scan_chunks(files, SECRET_SCAN_CHUNKS)
        )
    ]
    scanned: dict[str, list[object]] = {}
    for process in runs:
        stdout, stderr = process.communicate()
        if process.returncode != 0:
            process.kill()
            return {}, f"detect-secrets scan failed: {stderr.strip()}"
        scanned.update(json.loads(stdout).get("results", {}))
    return scanned, ""


@contextlib.contextmanager
def secret_scan_lock(cache: Path) -> Iterator[None]:
    lock_path = cache.with_name(cache.name + ".lock")
    lock_path.parent.mkdir(parents=True, exist_ok=True)
    with lock_path.open("w", encoding="utf-8") as handle:
        fcntl.flock(handle.fileno(), fcntl.LOCK_EX)
        try:
            yield
        finally:
            fcntl.flock(handle.fileno(), fcntl.LOCK_UN)


def check_secrets(
    root: Path = REPO_ROOT,
    baseline: Path = SECRETS_BASELINE,
    cache: Path = SECRET_SCAN_CACHE,
    scan: ScanRunner | None = None,
) -> list[str]:
    if not baseline.exists():
        return ["missing .secrets.baseline"]
    files = secret_scan_files(root)
    if not files:
        return []
    runner = scan or run_detect_secrets_scan
    tool = secret_scan_tool_id()
    with secret_scan_lock(cache):
        digests = secret_file_digests(files, root)
        cached = read_secret_scan_cache(cache, tool)
        reusable, dirty = secret_scan_cache_state(files, digests, cached)
        scanned, error = runner(root, dirty)
        if error:
            return [error]
        merged: dict[str, list[object]] = {name: list(items) for name, items in reusable.items()}
        merged.update(scanned)
        allowed = json.loads(baseline.read_text(encoding="utf-8")).get("results", {})
        findings = secret_delta(allowed, merged)
        write_secret_scan_cache(cache, tool, files, digests, merged)
        return findings
