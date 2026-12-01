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


DISCOUNT_MEASURED = 40.0
DISCOUNT_SHARE = 0.75
DISCOUNT_QUARTER = 10.0
DISCOUNT_HALF = 20.0
DISCOUNT_FULL = 40.0
HALF_SHARE = 0.5
CONTENDED_SHARE = 0.6
QUIET_SHARE = 0.0
CONTENDED_MAX_MS = 330.8612
CONTENDED_AVG_MS = 22.8156


def test_the_marble_rush_performance_proof_runs_on_both_front_ends() -> None:
    marble = next(m for m in _sample_proof_manifests() if m.project == "marble-rush")
    scripted = {entry.id for entry in sample_manifest.entries_for_front_end(marble, "scripted")}
    editor = {
        entry.id for entry in sample_manifest.entries_for_front_end(marble, "headless_editor")
    }
    assert "agent_authoring_perf_scripted" in scripted
    assert "editor_agent_authoring_perf" in editor


def _perf_failure_report(
    *,
    max_observed: float,
    avg_observed: float,
    max_ceiling: float = 2019.06,
    avg_ceiling: float = 10.3,
) -> dict[str, object]:
    return {
        "status": "failed",
        "checkpoints": [
            {
                "id": "authoring-workload-frame-budget",
                "status": "failed",
                "expected": (
                    f"max_frame_ms <= {max_ceiling:.4f}, "
                    f"avg_frame_ms <= {avg_ceiling:.4f} over 20 frames"
                ),
                "observed": f"max {max_observed:.4f} ms, avg {avg_observed:.4f} ms",
                "reason": "average above ceiling",
            }
        ],
        "messages": [],
    }


def test_the_contention_discount_cannot_discount_a_frame_below_a_quarter() -> None:
    assert verify_samples.MAX_CONTENTION_DISCOUNT == DISCOUNT_SHARE
    assert verify_samples.judged_frame_ms(DISCOUNT_MEASURED, 1.0) == DISCOUNT_QUARTER
    assert verify_samples.judged_frame_ms(DISCOUNT_MEASURED, DISCOUNT_SHARE) == DISCOUNT_QUARTER
    assert verify_samples.judged_frame_ms(DISCOUNT_MEASURED, HALF_SHARE) == DISCOUNT_HALF
    assert verify_samples.judged_frame_ms(DISCOUNT_MEASURED, QUIET_SHARE) == DISCOUNT_FULL


def test_a_perf_breach_explained_by_host_contention_is_accepted(tmp_path: Path) -> None:
    report_path = tmp_path / "report.json"
    report = _perf_failure_report(max_observed=CONTENDED_MAX_MS, avg_observed=CONTENDED_AVG_MS)
    assert verify_samples.accept_perf_under_contention(report, CONTENDED_SHARE, report_path) is True
    saved = json.loads(report_path.read_text(encoding="utf-8"))
    assert saved["status"] == "passed"
    assert saved["contention_share"] == CONTENDED_SHARE
    checkpoint = saved["checkpoints"][0]
    assert checkpoint["status"] == "passed"
    assert "contention_share=0.600" in checkpoint["observed"]
    assert checkpoint["reason"] is None


def test_a_perf_breach_on_a_quiet_host_stays_failed(tmp_path: Path) -> None:
    report_path = tmp_path / "report.json"
    report = _perf_failure_report(max_observed=CONTENDED_MAX_MS, avg_observed=CONTENDED_AVG_MS)
    assert verify_samples.accept_perf_under_contention(report, QUIET_SHARE, report_path) is False
    assert not report_path.exists()
    assert report["status"] == "failed"


def test_a_non_perf_failure_is_not_contention_adjusted() -> None:
    report: dict[str, object] = {
        "status": "failed",
        "checkpoints": [
            {
                "id": "pickup-1-collected",
                "status": "failed",
                "expected": "Pickup collected score 1",
                "observed": None,
                "reason": "missing",
            }
        ],
    }
    assert verify_samples.failed_checkpoints_are_perf_only(report) is False
