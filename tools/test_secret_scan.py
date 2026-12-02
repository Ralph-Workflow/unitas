from __future__ import annotations

import json
from typing import TYPE_CHECKING

from tools import secret_scan

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence
    from pathlib import Path


def _repo(tmp_path: Path) -> Path:
    root = tmp_path / "repo"
    (root / "pkg").mkdir(parents=True)
    (root / "pkg" / "a.py").write_text("print('a')\n", encoding="utf-8")
    (root / "pkg" / "b.py").write_text("print('b')\n", encoding="utf-8")
    return root


def _baseline(tmp_path: Path, results: dict[str, list[dict[str, object]]] | None = None) -> Path:
    path = tmp_path / "baseline.json"
    path.write_text(json.dumps({"results": results or {}}), encoding="utf-8")
    return path


def _recording_scan(
    calls: list[list[str]],
    findings: Mapping[str, Sequence[object]] | None = None,
) -> secret_scan.ScanRunner:
    def scan(root: Path, files: Sequence[str]) -> tuple[dict[str, list[object]], str]:
        del root
        calls.append(list(files))
        return {name: list(items) for name, items in (findings or {}).items()}, ""

    return scan


def test_secret_scan_rescans_only_the_changed_file(tmp_path: Path) -> None:
    root = _repo(tmp_path)
    baseline = _baseline(tmp_path)
    cache = tmp_path / "cache" / "secret_scan_cache.json"
    calls: list[list[str]] = []

    assert secret_scan.check_secrets(root, baseline, cache, _recording_scan(calls)) == []
    assert sorted(calls[-1]) == ["pkg/a.py", "pkg/b.py"]

    (root / "pkg" / "b.py").write_text("print('b2')\n", encoding="utf-8")
    assert secret_scan.check_secrets(root, baseline, cache, _recording_scan(calls)) == []
    assert calls[-1] == ["pkg/b.py"]


def test_secret_scan_reports_a_finding_the_baseline_does_not_allow(tmp_path: Path) -> None:
    root = _repo(tmp_path)
    baseline = _baseline(tmp_path)
    cache = tmp_path / "cache" / "secret_scan_cache.json"
    finding = {"type": "Keyword Detector", "filename": "pkg/a.py", "line_number": 1}
    calls: list[list[str]] = []

    findings = secret_scan.check_secrets(
        root, baseline, cache, _recording_scan(calls, {"pkg/a.py": [finding]})
    )

    assert findings == ["secret finding not in baseline: pkg/a.py Keyword Detector"]


def test_secret_scan_reevaluates_a_changed_baseline_without_rescanning(tmp_path: Path) -> None:
    root = _repo(tmp_path)
    baseline = _baseline(tmp_path)
    cache = tmp_path / "cache" / "secret_scan_cache.json"
    finding = {"type": "Keyword Detector", "filename": "pkg/a.py", "line_number": 1}
    calls: list[list[str]] = []

    assert secret_scan.check_secrets(
        root, baseline, cache, _recording_scan(calls, {"pkg/a.py": [finding]})
    ) == ["secret finding not in baseline: pkg/a.py Keyword Detector"]
    baseline.write_text(json.dumps({"results": {"pkg/a.py": [finding]}}), encoding="utf-8")

    assert secret_scan.check_secrets(root, baseline, cache, _recording_scan(calls)) == []
    assert calls[-1] == []


def test_secret_scan_drops_a_removed_file_from_the_cache(tmp_path: Path) -> None:
    root = _repo(tmp_path)
    baseline = _baseline(tmp_path)
    cache = tmp_path / "cache" / "secret_scan_cache.json"
    calls: list[list[str]] = []

    secret_scan.check_secrets(root, baseline, cache, _recording_scan(calls))
    (root / "pkg" / "b.py").unlink()

    assert secret_scan.check_secrets(root, baseline, cache, _recording_scan(calls)) == []
    assert calls[-1] == []
    cached = json.loads(cache.read_text(encoding="utf-8"))
    assert "pkg/b.py" not in cached["files"]


def test_secret_scan_rescans_everything_when_the_scanner_changes(tmp_path: Path) -> None:
    root = _repo(tmp_path)
    baseline = _baseline(tmp_path)
    cache = tmp_path / "cache" / "secret_scan_cache.json"
    calls: list[list[str]] = []

    secret_scan.check_secrets(root, baseline, cache, _recording_scan(calls))
    cached = json.loads(cache.read_text(encoding="utf-8"))
    cached["tool"] = "an-older-scanner"
    cache.write_text(json.dumps(cached), encoding="utf-8")

    secret_scan.check_secrets(root, baseline, cache, _recording_scan(calls))
    assert sorted(calls[-1]) == ["pkg/a.py", "pkg/b.py"]


def test_secret_scan_reports_a_missing_baseline(tmp_path: Path) -> None:
    root = _repo(tmp_path)
    calls: list[list[str]] = []

    findings = secret_scan.check_secrets(
        root, tmp_path / "absent.json", tmp_path / "cache.json", _recording_scan(calls)
    )

    assert findings == ["missing .secrets.baseline"]
    assert calls == []
