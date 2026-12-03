from __future__ import annotations

import json
from typing import TYPE_CHECKING

from tools import verify_samples

if TYPE_CHECKING:
    from pathlib import Path


def _packaged_app(root: Path, target: str, magic: bytes, executable_name: str) -> tuple[Path, Path]:
    app_path = root / target / "WicksLantern.app"
    app_path.mkdir(parents=True)
    (app_path / "bundle.manifest").write_text(
        "build_identifier=wick-lantern-build-0001\n", encoding="utf-8"
    )
    (app_path / verify_samples.PACKAGE_TARGET_RUNTIME_LIBRARY[target]).write_bytes(b"")
    launch_artifact = app_path / executable_name
    launch_artifact.write_bytes(magic + b"\x00" * 64)
    return app_path, launch_artifact


def _report_document(target: str) -> dict[str, object]:
    return {
        "target": f"{target}-x86_64",
        "architecture": "x86_64",
        "configuration": "release",
        "company_name": "Wicks",
        "product_name": "WicksLantern",
        "application_identifier": "com.wicks.lantern",
        "version": "0.1.0",
        "build_identifier": "wick-lantern-build-0001",
        "included_scenes": ["Assets/Scenes/Main.unity"],
        "assets": ["Assets/Scenes/Main.unity"],
        "elapsed_ms": 12,
        "total_size_bytes": 4096,
        "category_sizes": [{"category": "scenes", "size_bytes": 4096}],
        "major_contributors": [
            {
                "path": "Assets/Scenes/Main.unity",
                "category": "scenes",
                "size_bytes": 4096,
                "content_hash": "build-hash-0001",
            }
        ],
        "development_diagnostics_included": False,
        "unsupported_behaviors": [],
        "compatibility_findings": [
            {
                "feature_id": "rendering.pipelines",
                "tier": "native",
                "state": "supported",
                "behavior": "uses the native render pipeline",
                "relied_upon_unity_differences": [],
                "observable_consequence": "none",
                "conditions": [],
                "related_findings": [],
            }
        ],
        "managed_payload": [],
        "licensing": {"governing_license": "MIT", "spdx_id": "MIT", "notices": []},
    }


def _packaged_report(
    target: str, app_path: Path, launch_artifact: Path, report_path: Path
) -> dict[str, object]:
    identifier = f"{target}-x86_64"
    warnings: list[dict[str, object]] = []
    if target != verify_samples.LAUNCHED_PACKAGE_TARGET:
        warnings.append(
            {
                "code": "package.not_launched",
                "message": f"the {target} package was staged on this host but not launched",
                "source": f"{target} package",
                "remedy": f"launch the {target} package on a {target} host",
            }
        )
    document = _report_document(target)
    document["outcome"] = "succeeded"
    document["errors"] = []
    document["warnings"] = warnings
    document["output_location"] = str(app_path)
    document["launch_artifact"] = str(launch_artifact)
    document["startup_time"] = {"status": "unavailable", "basis": "build", "detail": "not launched"}
    document["target_availability"] = [
        {
            "target": identifier,
            "state": "available",
            "cause": None,
            "tool": None,
            "version_found": None,
            "required_range": None,
            "resolving_action": None,
            "tools": [],
        }
    ]
    document["desktop_packaging"] = [
        {
            "target": identifier,
            "state": "packaged",
            "app_path": str(app_path),
            "launch_artifact": str(launch_artifact),
            "build_report_path": str(report_path),
            "launched": target == verify_samples.LAUNCHED_PACKAGE_TARGET,
            "cause": None,
            "tool": None,
            "version_found": None,
            "required_range": None,
            "resolving_action": None,
        }
    ]
    return document


def _unavailable_report(target: str, report_path: Path, resolving_action: str) -> dict[str, object]:
    identifier = f"{target}-x86_64"
    document = _report_document(target)
    document["outcome"] = "failed"
    document["errors"] = [
        {
            "code": "toolchain.missing_toolchain",
            "message": f"target '{identifier}' is externally unavailable on this host",
            "source": "msbuild",
            "remedy": resolving_action,
        }
    ]
    document["warnings"] = []
    document["output_location"] = None
    document["launch_artifact"] = None
    document["startup_time"] = {"status": "unavailable", "basis": "build", "detail": "not built"}
    document["target_availability"] = [
        {
            "target": identifier,
            "state": "externally_unavailable",
            "cause": "missing_toolchain",
            "tool": "msbuild",
            "version_found": None,
            "required_range": ">=17.0",
            "resolving_action": resolving_action,
            "tools": [],
        }
    ]
    document["desktop_packaging"] = [
        {
            "target": identifier,
            "state": "externally_unavailable",
            "app_path": None,
            "launch_artifact": None,
            "build_report_path": str(report_path),
            "launched": False,
            "cause": "missing_toolchain",
            "tool": "msbuild",
            "version_found": None,
            "required_range": ">=17.0",
            "resolving_action": resolving_action,
        }
    ]
    return document


def _packaged_failure(target: str, lines: list[str]) -> str:
    caught: str | None = None
    try:
        verify_samples.check_packaged_target(target, lines)
    except verify_samples.PackagedProofError as error:
        caught = str(error)
    assert caught is not None
    return caught


def test_packaged_target_rejects_a_macho_artifact_named_as_a_windows_executable(
    tmp_path: Path,
) -> None:
    app_path, launch_artifact = _packaged_app(
        tmp_path, "windows", b"\xcf\xfa\xed\xfe", "WicksLantern.exe"
    )
    report_path = tmp_path / "windows" / "build-report.json"
    report_path.write_text(
        json.dumps(_packaged_report("windows", app_path, launch_artifact, report_path)),
        encoding="utf-8",
    )
    lines = [
        f"packaged_app[windows]={app_path}",
        f"build_report[windows]={report_path}",
        f"launch_artifact[windows]={launch_artifact}",
    ]
    caught = _packaged_failure("windows", lines)
    assert "not a windows executable" in caught


def test_packaged_target_rejects_an_unavailable_report_without_a_resolving_action(
    tmp_path: Path,
) -> None:
    report_path = tmp_path / "windows" / "build-report.json"
    report_path.parent.mkdir(parents=True)
    report_path.write_text(
        json.dumps(_unavailable_report("windows", report_path, "")),
        encoding="utf-8",
    )
    honest_lines = [
        f"build_report[windows]={report_path}",
        "unavailable[windows]=msbuild",
        "resolving_action[windows]=install the toolchain",
    ]
    caught = _packaged_failure("windows", honest_lines)
    assert "records no resolving action" in caught
    caught = _packaged_failure(
        "windows",
        [
            f"build_report[windows]={report_path}",
            "unavailable[windows]=msbuild",
        ],
    )
    assert "resolving action" in caught


def test_packaged_target_accepts_a_report_shaped_like_a_real_packaged_build(
    tmp_path: Path,
) -> None:
    app_path, launch_artifact = _packaged_app(tmp_path, "windows", b"MZ", "WicksLantern.exe")
    report_path = tmp_path / "windows" / "build-report.json"
    report_path.write_text(
        json.dumps(_packaged_report("windows", app_path, launch_artifact, report_path)),
        encoding="utf-8",
    )
    lines = [
        f"packaged_app[windows]={app_path}",
        f"build_report[windows]={report_path}",
        f"launch_artifact[windows]={launch_artifact}",
    ]
    artifact, app = verify_samples.check_packaged_target("windows", lines)
    assert artifact == launch_artifact
    assert app == app_path


def test_packaged_report_accepts_a_packaged_host_target_and_an_unavailable_target(
    tmp_path: Path,
) -> None:
    app_path, launch_artifact = _packaged_app(
        tmp_path, "macos", b"\xcf\xfa\xed\xfe", "WicksLantern"
    )
    report_path = tmp_path / "macos" / "build-report.json"
    report_path.write_text(
        json.dumps(_packaged_report("macos", app_path, launch_artifact, report_path)),
        encoding="utf-8",
    )
    lines = [
        f"packaged_app[macos]={app_path}",
        f"build_report[macos]={report_path}",
        f"launch_artifact[macos]={launch_artifact}",
    ]
    for target in ("windows", "linux"):
        unavailable_report_path = tmp_path / target / "build-report.json"
        unavailable_report_path.parent.mkdir(parents=True)
        unavailable_report_path.write_text(
            json.dumps(
                _unavailable_report(target, unavailable_report_path, "install the toolchain")
            ),
            encoding="utf-8",
        )
        lines.append(f"build_report[{target}]={unavailable_report_path}")
        lines.append(f"unavailable[{target}]=msbuild")
        lines.append(f"resolving_action[{target}]=install the toolchain")
    log_path = tmp_path / "package.log"
    log_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    executable, bundle_dir = verify_samples.check_packaged_report(log_path)
    assert executable == launch_artifact
    assert bundle_dir == app_path


def test_macos_launcher_passes_when_it_runs_a_macho_player(tmp_path: Path) -> None:
    app_path = tmp_path / "WicksLantern.app" / "Contents" / "MacOS"
    app_path.mkdir(parents=True)
    player = app_path / "unitas-player"
    player.write_bytes(b"\xcf\xfa\xed\xfe" + b"\x00" * 64)
    launcher = app_path / "WicksLantern"
    launcher.write_text(
        '#!/bin/sh\nhere=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)\n'
        'exec "$here/unitas-player" "$here/../Resources" --windowed "$@"\n',
        encoding="utf-8",
    )
    verify_samples.check_artifact_magic("macos", launcher)


def test_macos_launcher_fails_when_it_runs_a_foreign_binary(tmp_path: Path) -> None:
    app_path = tmp_path / "WicksLantern.app" / "Contents" / "MacOS"
    app_path.mkdir(parents=True)
    (app_path / "unitas-player").write_bytes(b"\x7fELF" + b"\x00" * 64)
    launcher = app_path / "WicksLantern"
    launcher.write_text(
        '#!/bin/sh\nhere=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)\n'
        'exec "$here/unitas-player" "$here/../Resources" --windowed "$@"\n',
        encoding="utf-8",
    )
    raised: verify_samples.PackagedProofError | None = None
    try:
        verify_samples.check_artifact_magic("macos", launcher)
    except verify_samples.PackagedProofError as error:
        raised = error
    assert raised is not None, "PackagedProofError was not raised"
