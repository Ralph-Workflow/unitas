from __future__ import annotations

import json
import queue
from typing import TYPE_CHECKING
from unittest import mock

from tools import sample_manifest, verify_samples

if TYPE_CHECKING:
    from collections.abc import Callable
    from pathlib import Path


def _assert_packaged_proof_error(match: str, call: Callable[[], object]) -> None:
    raised: verify_samples.PackagedProofError | None = None
    try:
        call()
    except verify_samples.PackagedProofError as error:
        raised = error
    assert raised is not None, "PackagedProofError was not raised"
    assert match in str(raised), f"expected {match!r} in {str(raised)!r}"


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


PACKAGED_SOURCE_SCENE = "Assets/Scenes/Rootway.unity"
PACKAGED_PAYLOAD = "Cooked/scene-0123456789abcdef.ucsn"


def _packaged_project(root: Path, scene_reference: str) -> tuple[Path, Path]:
    project_dir = root / "demo"
    scene = project_dir / PACKAGED_SOURCE_SCENE
    scene.parent.mkdir(parents=True)
    scene.write_text("", encoding="utf-8")
    scenario = project_dir / "Scenarios" / "movement.json"
    scenario.parent.mkdir(parents=True)
    scenario.write_text(
        json.dumps(
            {
                "name": "movement",
                "steps": [{"load_scene": {"path": scene_reference}}],
                "checkpoints": [],
            }
        ),
        encoding="utf-8",
    )
    return project_dir, scenario


def _packaged_bundle(root: Path) -> Path:
    bundle_dir = root / "bundle"
    bundle_dir.mkdir(parents=True)
    (bundle_dir / "bundle.manifest").write_text(
        "format_version=2\n"
        "entry.0.index=0\n"
        f"entry.0.source_path={PACKAGED_SOURCE_SCENE}\n"
        f"entry.0.staged_path={PACKAGED_PAYLOAD}\n",
        encoding="utf-8",
    )
    return bundle_dir


def _loaded_scene_path(document: dict[str, object]) -> str:
    steps = document["steps"]
    assert isinstance(steps, list)
    step = steps[0]
    assert isinstance(step, dict)
    load_scene = step["load_scene"]
    assert isinstance(load_scene, dict)
    path = load_scene["path"]
    assert isinstance(path, str)
    return path


def _document_error(scenario: Path, project_dir: Path, bundle_dir: Path) -> str:
    try:
        verify_samples.packaged_scenario_document(scenario, project_dir, bundle_dir)
    except verify_samples.PackagedProofError as error:
        return str(error)
    return ""


def test_the_scenario_request_carries_the_document_the_project_and_the_repeat(
    tmp_path: Path,
) -> None:
    document: dict[str, object] = {"name": "movement", "steps": []}
    project_dir = tmp_path / "demo"
    request = verify_samples.packaged_scenario_request(document, project_dir)
    assert request == {
        "cmd": "scenario",
        "document": document,
        "base_directory": str(project_dir),
        "repeat": verify_samples.PACKAGED_SCENARIO_REPEAT,
    }


def test_the_packaged_document_points_the_scene_at_the_cooked_payload(tmp_path: Path) -> None:
    project_dir, scenario = _packaged_project(tmp_path, PACKAGED_SOURCE_SCENE)
    bundle_dir = _packaged_bundle(tmp_path)
    document = verify_samples.packaged_scenario_document(scenario, project_dir, bundle_dir)
    assert _loaded_scene_path(document) == str(bundle_dir / PACKAGED_PAYLOAD)


def test_a_repository_relative_scene_resolves_to_the_cooked_payload(tmp_path: Path) -> None:
    project_dir, scenario = _packaged_project(tmp_path, "demo/Assets/Scenes/Rootway.unity")
    bundle_dir = _packaged_bundle(tmp_path)
    with mock.patch.object(verify_samples, "REPO_ROOT", tmp_path):
        document = verify_samples.packaged_scenario_document(scenario, project_dir, bundle_dir)
    assert _loaded_scene_path(document) == str(bundle_dir / PACKAGED_PAYLOAD)


def test_a_scene_the_bundle_does_not_carry_is_refused(tmp_path: Path) -> None:
    project_dir, scenario = _packaged_project(tmp_path, PACKAGED_SOURCE_SCENE)
    bundle_dir = _packaged_bundle(tmp_path)
    (bundle_dir / "bundle.manifest").write_text("format_version=2\n", encoding="utf-8")
    message = _document_error(scenario, project_dir, bundle_dir)
    assert PACKAGED_SOURCE_SCENE in message


def test_every_packaged_assertion_must_match_the_captured_log() -> None:
    errors = ["Ember collected: 1 glow 100 chain x1", "Checkpoint lit: Checkpoint_2"]
    assertions = (r"Ember collected: \d+ glow \d+ chain x\d+", r"Checkpoint lit: Checkpoint_2")
    assert verify_samples.missing_packaged_assertions(errors, assertions) == ()
    unmatched = verify_samples.missing_packaged_assertions(
        errors, (r"Checkpoint lit: Checkpoint_9",)
    )
    assert unmatched == (r"Checkpoint lit: Checkpoint_9",)


def test_a_failed_scenario_report_fails_the_packaged_run() -> None:
    report: dict[str, object] = {"status": "failed", "checkpoints": []}
    failures = verify_samples.packaged_run_failures(
        report,
        ["Ember collected"],
        (r"Ember collected",),
    )
    assert failures == ("the scenario report status is 'failed'",)


def test_a_passed_scenario_report_still_needs_every_assertion() -> None:
    report: dict[str, object] = {"status": "passed", "checkpoints": []}
    failures = verify_samples.packaged_run_failures(
        report, ["Ember collected"], (r"Checkpoint lit",)
    )
    assert failures == (r"Checkpoint lit",)


def test_the_packaged_run_packages_the_project_and_sends_the_scenario(tmp_path: Path) -> None:
    project_dir, _ = _packaged_project(tmp_path, PACKAGED_SOURCE_SCENE)
    bundle_dir = _packaged_bundle(tmp_path)
    entry = sample_manifest.ScenarioEntry(
        id="packaged_happy_path",
        scenario="Scenarios/movement.json",
        arguments=(),
        persistence=None,
        references=(),
        enabled=True,
        reason=None,
        packaged=sample_manifest.PackagedProofContract(("Ember collected",)),
        front_ends=("scripted", "packaged_replay"),
    )
    with (
        mock.patch.object(verify_samples, "run_step", return_value=0),
        mock.patch.object(
            verify_samples,
            "check_packaged_report",
            return_value=(tmp_path / "player", bundle_dir),
        ),
        mock.patch.object(verify_samples, "packaged_player_scenario", return_value=0) as player,
    ):
        rc = verify_samples.run_packaged_contract("demo", entry, {"BASE": "1"}, project_dir)
    assert rc == 0
    request = player.call_args.args[3]
    assert request["cmd"] == "scenario"
    assert request["repeat"] == verify_samples.PACKAGED_SCENARIO_REPEAT
    assert request["base_directory"] == str(project_dir)
    assert _loaded_scene_path(request["document"]) == str(bundle_dir / PACKAGED_PAYLOAD)
    assert player.call_args.args[4] == ("Ember collected",)


def test_a_contract_without_an_assertion_never_packages(tmp_path: Path) -> None:
    entry = sample_manifest.ScenarioEntry(
        id="packaged_happy_path",
        scenario="Scenarios/movement.json",
        arguments=(),
        persistence=None,
        references=(),
        enabled=True,
        reason=None,
        packaged=None,
        front_ends=("scripted", "packaged_replay"),
    )
    with mock.patch.object(verify_samples, "run_step") as run:
        rc = verify_samples.run_packaged_contract("demo", entry, {"BASE": "1"}, tmp_path)
    assert rc == 1
    run.assert_not_called()


def _packaged_entry(arguments: tuple[str, ...]) -> sample_manifest.ScenarioEntry:
    return sample_manifest.ScenarioEntry(
        id="packaged_happy_path",
        scenario="Scenarios/movement.json",
        arguments=arguments,
        persistence=None,
        references=(),
        enabled=True,
        reason=None,
        packaged=sample_manifest.PackagedProofContract(("Ember collected",)),
        front_ends=("scripted", "packaged_replay"),
    )


def _packaged_request(
    tmp_path: Path,
    entry: sample_manifest.ScenarioEntry,
) -> dict[str, object]:
    project_dir, _ = _packaged_project(tmp_path, PACKAGED_SOURCE_SCENE)
    bundle_dir = _packaged_bundle(tmp_path)
    with (
        mock.patch.object(verify_samples, "run_step", return_value=0),
        mock.patch.object(
            verify_samples,
            "check_packaged_report",
            return_value=(tmp_path / "player", bundle_dir),
        ),
        mock.patch.object(verify_samples, "packaged_player_scenario", return_value=0) as player,
    ):
        rc = verify_samples.run_packaged_contract("demo", entry, {"BASE": "1"}, project_dir)
    assert rc == 0
    request = player.call_args.args[3]
    assert isinstance(request, dict)
    return request


def test_a_packaged_contract_forwards_its_frame_rates(tmp_path: Path) -> None:
    request = _packaged_request(
        tmp_path,
        _packaged_entry(("--repeat", "2", "--frame-rates", "30,60,144,240")),
    )
    assert request["frame_rates"] == [30.0, 60.0, 144.0, 240.0]


def test_a_packaged_contract_without_frame_rates_omits_them(tmp_path: Path) -> None:
    request = _packaged_request(tmp_path, _packaged_entry(("--repeat", "2")))
    assert "frame_rates" not in request


def _drive_packaged(
    payload: dict[str, object],
    frame_rates: list[float] | None = None,
) -> dict[str, object]:
    request: dict[str, object] = {"cmd": "scenario"}
    if frame_rates is not None:
        request["frame_rates"] = list(frame_rates)
    with mock.patch.object(verify_samples, "control_request", return_value=payload):
        return verify_samples.drive_packaged_scenario(
            mock.MagicMock(),
            queue.Queue(),
            0.0,
            request,
        )


def _sweep_failure_reason(payload: dict[str, object], frame_rates: list[float]) -> str:
    try:
        _drive_packaged(payload, frame_rates)
    except verify_samples.PackagedProofError as error:
        return str(error)
    return ""


def test_a_failed_frame_rate_sweep_fails_the_packaged_run() -> None:
    payload: dict[str, object] = {"report": {"status": "passed"}, "sweep": "fail"}
    _assert_packaged_proof_error("sweep", lambda: _drive_packaged(payload, [30.0, 60.0]))


def test_a_missing_sweep_verdict_fails_the_packaged_run() -> None:
    payload: dict[str, object] = {"report": {"status": "passed"}}
    _assert_packaged_proof_error("sweep", lambda: _drive_packaged(payload, [30.0, 60.0]))


def test_a_passed_frame_rate_sweep_is_accepted() -> None:
    payload: dict[str, object] = {"report": {"status": "passed"}, "sweep": "pass"}
    assert _drive_packaged(payload, [30.0, 60.0]) == {"status": "passed"}


def test_a_sweep_verdict_is_optional_without_frame_rates() -> None:
    payload: dict[str, object] = {"report": {"status": "passed"}}
    assert _drive_packaged(payload) == {"status": "passed"}


def test_a_missing_scenario_report_reads_as_no_report(tmp_path: Path) -> None:
    missing = tmp_path / "missing_report.json"
    assert verify_samples.read_report(missing) is None


def test_a_scenario_report_that_exists_still_reads_its_verdict(tmp_path: Path) -> None:
    report_path = tmp_path / "scenario_report.json"
    report_path.write_text('{"status": "passed"}', encoding="utf-8")
    report = verify_samples.read_report(report_path)
    assert report is not None
    assert report.get("status") == "passed"
