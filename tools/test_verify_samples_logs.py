from __future__ import annotations

import json
from typing import TYPE_CHECKING
from unittest import mock

from tools import sample_manifest, verify_samples

if TYPE_CHECKING:
    from pathlib import Path


def _sample_proof_manifests() -> list[sample_manifest.SampleManifest]:
    return sample_manifest.load_manifests(verify_samples.REPO_ROOT)


def _scenario_with_absent_logs(path: Path, forbidden: list[str]) -> Path:
    path.write_text(
        json.dumps({"name": path.stem, "absent_logs": forbidden}),
        encoding="utf-8",
    )
    return path


def _report_with_messages(path: Path, messages: list[str]) -> Path:
    path.write_text(
        json.dumps(
            {
                "status": "passed",
                "messages": [
                    {"severity": "log", "frame": index, "message": message}
                    for index, message in enumerate(messages)
                ],
            }
        ),
        encoding="utf-8",
    )
    return path


def _editor_cli_output(messages: list[str]) -> str:
    payload = {
        "scenario": "editor_scenario",
        "status": "passed",
        "setup": {"ok": True, "scene": None, "error": None},
        "steps": [],
        "checkpoints": [],
        "messages": [
            {"severity": "log", "frame": index, "message": message}
            for index, message in enumerate(messages)
        ],
        "captures": [],
    }
    result = {
        "ok": True,
        "exitCode": 0,
        "operations": [
            {
                "operation": "scenario.run",
                "outcome": "succeeded",
                "result": {"content": payload},
            }
        ],
    }
    return json.dumps(result)


def _editor_step(scenario: Path, capture: Path, cwd: Path) -> verify_samples.EditorStep:
    return verify_samples.EditorStep(
        "editor-scenario-marble-rush:editor",
        ["dotnet", "Unitas.Editor.dll", "-runScenario", str(scenario)],
        30.0,
        capture,
        cwd,
    )


def test_absent_logs_fail_the_run_when_the_scenario_produced_the_line(tmp_path: Path) -> None:
    scenario = _scenario_with_absent_logs(tmp_path / "scenario.json", ["triggered twice"])
    report = _report_with_messages(tmp_path / "report.json", ["Pickup_1 triggered twice"])
    assert verify_samples.check_absent_logs(scenario, report) == 1


def test_absent_logs_pass_when_the_scenario_stayed_quiet(tmp_path: Path) -> None:
    scenario = _scenario_with_absent_logs(tmp_path / "scenario.json", ["triggered twice"])
    report = _report_with_messages(tmp_path / "report.json", ["Pickup collected score 1"])
    assert verify_samples.check_absent_logs(scenario, report) == 0


def test_headless_editor_steps_enforce_the_absent_logs_of_the_scenario(tmp_path: Path) -> None:
    scenario = _scenario_with_absent_logs(tmp_path / "editor_scenario.json", ["triggered twice"])
    capture = tmp_path / "editor-scenario-marble-rush:editor.log"
    capture.write_text(_editor_cli_output(["Pickup_1 triggered twice"]), encoding="utf-8")
    step = _editor_step(scenario, capture, tmp_path)
    with mock.patch.object(verify_samples, "run_step", return_value=0):
        results = verify_samples.run_editor_steps([step], {"BASE": "1"})
    assert results == [("editor-scenario-marble-rush:editor", 1)]


def test_headless_editor_steps_pass_when_the_scenario_stayed_quiet(tmp_path: Path) -> None:
    scenario = _scenario_with_absent_logs(tmp_path / "editor_scenario.json", ["triggered twice"])
    capture = tmp_path / "editor-scenario-marble-rush:editor.log"
    capture.write_text(_editor_cli_output(["Pickup collected score 1"]), encoding="utf-8")
    step = _editor_step(scenario, capture, tmp_path)
    with mock.patch.object(verify_samples, "run_step", return_value=0):
        results = verify_samples.run_editor_steps([step], {"BASE": "1"})
    assert results == [("editor-scenario-marble-rush:editor", 0)]


def test_every_lane_step_carries_the_report_the_absent_logs_check_reads() -> None:
    manifests = _sample_proof_manifests()
    for step in verify_samples.editor_lane_steps(manifests, verify_samples.REPO_ROOT):
        assert step.capture_path.name == f"{step.name}.log"
        assert step.capture_path.parent == verify_samples.REPORT_DIR
        assert verify_samples.editor_scenario_path(step).is_absolute()


def test_the_marble_rush_performance_proof_runs_on_both_front_ends() -> None:
    marble = next(m for m in _sample_proof_manifests() if m.project == "marble-rush")
    scripted = {entry.id for entry in sample_manifest.entries_for_front_end(marble, "scripted")}
    editor = {
        entry.id for entry in sample_manifest.entries_for_front_end(marble, "headless_editor")
    }
    assert "agent_authoring_perf_scripted" in scripted
    assert "editor_agent_authoring_perf" in editor
