from __future__ import annotations

import json
from typing import TYPE_CHECKING

from tools import sample_manifest, verify_web

if TYPE_CHECKING:
    from pathlib import Path

EXPECTED_FOCUS_DELIVERIES = 2


class TestSampleManifestLoader:
    ENTRY_COUNT = 3

    def _write_manifest(self, root: Path, text: str) -> Path:
        scenarios = root / "samples" / "demo" / "Scenarios"
        scenarios.mkdir(parents=True, exist_ok=True)
        (scenarios / "one.scenario.json").write_text("{}", encoding="utf-8")
        (scenarios / "two.scenario.json").write_text("{}", encoding="utf-8")
        (root / "samples" / "demo" / "refs").mkdir(parents=True, exist_ok=True)
        (root / "samples" / "demo" / "refs" / "baseline.bmp").write_text("bmp", encoding="utf-8")
        manifest = scenarios / "sample-proof.json"
        manifest.write_text(text, encoding="utf-8")
        return manifest

    def _assert_manifest_error(self, root: Path, text: str, fragment: str) -> None:
        self._write_manifest(root, text)
        caught: str | None = None
        try:
            sample_manifest.load_manifests(root)
        except sample_manifest.ManifestError as error:
            caught = str(error)
        assert caught is not None
        assert fragment in caught

    def test_duplicate_entry_ids_are_rejected(self, tmp_path: Path) -> None:
        self._assert_manifest_error(
            tmp_path,
            json.dumps(
                {
                    "project": "demo",
                    "front_ends": ["scripted"],
                    "entries": [
                        {"id": "a", "scenario": "Scenarios/one.scenario.json", "enabled": True},
                        {"id": "a", "scenario": "Scenarios/two.scenario.json", "enabled": True},
                    ],
                }
            ),
            "duplicate entry id 'a'",
        )

    def test_parent_directory_escape_is_rejected(self, tmp_path: Path) -> None:
        self._assert_manifest_error(
            tmp_path,
            json.dumps(
                {
                    "project": "demo",
                    "front_ends": ["scripted"],
                    "entries": [
                        {
                            "id": "a",
                            "scenario": "../other/secret.scenario.json",
                            "enabled": False,
                            "reason": "x",
                        }
                    ],
                }
            ),
            "project-relative",
        )

    def test_absolute_scenario_path_is_rejected(self, tmp_path: Path) -> None:
        self._assert_manifest_error(
            tmp_path,
            json.dumps(
                {
                    "project": "demo",
                    "front_ends": ["scripted"],
                    "entries": [
                        {"id": "a", "scenario": "/etc/passwd", "enabled": False, "reason": "x"}
                    ],
                }
            ),
            "project-relative",
        )

    def test_missing_scenario_file_is_rejected_for_enabled_entry(self, tmp_path: Path) -> None:
        self._assert_manifest_error(
            tmp_path,
            json.dumps(
                {
                    "project": "demo",
                    "front_ends": ["scripted"],
                    "entries": [
                        {"id": "a", "scenario": "Scenarios/gone.scenario.json", "enabled": True}
                    ],
                }
            ),
            "scenario file is missing",
        )

    def test_missing_reference_file_is_rejected_for_enabled_entry(self, tmp_path: Path) -> None:
        self._assert_manifest_error(
            tmp_path,
            json.dumps(
                {
                    "project": "demo",
                    "front_ends": ["scripted"],
                    "entries": [
                        {
                            "id": "a",
                            "scenario": "Scenarios/one.scenario.json",
                            "references": ["refs/gone.bmp"],
                            "enabled": True,
                        }
                    ],
                }
            ),
            "reference file is missing",
        )

    def test_unknown_front_end_is_rejected(self, tmp_path: Path) -> None:
        self._assert_manifest_error(
            tmp_path,
            json.dumps(
                {
                    "project": "demo",
                    "front_ends": ["telepathy"],
                    "entries": [
                        {"id": "a", "scenario": "Scenarios/one.scenario.json", "enabled": True}
                    ],
                }
            ),
            "unknown front ends",
        )

    def test_invalid_persistence_is_rejected(self, tmp_path: Path) -> None:
        self._assert_manifest_error(
            tmp_path,
            json.dumps(
                {
                    "project": "demo",
                    "front_ends": ["scripted"],
                    "entries": [
                        {
                            "id": "a",
                            "scenario": "Scenarios/one.scenario.json",
                            "persistence": "eternal",
                            "enabled": True,
                        }
                    ],
                }
            ),
            "'persistence' must be",
        )

    def test_disabled_entry_without_reason_is_rejected(self, tmp_path: Path) -> None:
        self._assert_manifest_error(
            tmp_path,
            json.dumps(
                {
                    "project": "demo",
                    "front_ends": ["scripted"],
                    "entries": [
                        {"id": "a", "scenario": "Scenarios/one.scenario.json", "enabled": False}
                    ],
                }
            ),
            "needs a non-empty 'reason'",
        )

    def test_packaged_contract_without_packaged_replay_front_end_is_rejected(
        self, tmp_path: Path
    ) -> None:
        self._assert_manifest_error(
            tmp_path,
            json.dumps(
                {
                    "project": "demo",
                    "front_ends": ["scripted"],
                    "entries": [
                        {
                            "id": "a",
                            "scenario": "Scenarios/one.scenario.json",
                            "enabled": True,
                            "packaged": {"assertions": ["score is 12"]},
                            "persistence": "shared",
                        }
                    ],
                }
            ),
            "packaged contract",
        )

    def test_happy_path_resolves_enabled_entries_with_immutable_records(
        self, tmp_path: Path
    ) -> None:
        self._write_manifest(
            tmp_path,
            json.dumps(
                {
                    "project": "demo",
                    "front_ends": ["scripted", "headless_editor", "packaged_replay"],
                    "entries": [
                        {
                            "id": "a",
                            "scenario": "Scenarios/one.scenario.json",
                            "arguments": ["--repeat", "2"],
                            "persistence": "shared",
                            "references": ["refs/baseline.bmp"],
                            "enabled": True,
                        },
                        {
                            "id": "b",
                            "scenario": "Scenarios/two.scenario.json",
                            "enabled": False,
                            "reason": "flaky on metal",
                            "packaged": {"assertions": []},
                        },
                        {
                            "id": "c",
                            "scenario": "Scenarios/two.scenario.json",
                            "persistence": "isolated",
                            "enabled": True,
                            "packaged": {"assertions": ["score is 12"]},
                        },
                    ],
                }
            ),
        )
        manifests = sample_manifest.load_manifests(tmp_path)
        assert [manifest.project for manifest in manifests] == ["demo"]
        manifest = manifests[0]
        assert manifest.front_ends == ("scripted", "headless_editor", "packaged_replay")
        assert manifest.path == "samples/demo/Scenarios/sample-proof.json"
        assert len(manifest.entries) == self.ENTRY_COUNT
        enabled = sample_manifest.entries_for_front_end(manifest, "packaged_replay")
        assert [entry.id for entry in enabled] == ["c"]
        scripted = sample_manifest.entries_for_front_end(manifest, "scripted")
        assert [entry.id for entry in scripted] == ["a", "c"]
        frozen_violation_caught = False
        mutation_target: sample_manifest.ScenarioEntry = manifest.entries[0]
        try:
            mutation_target.__setattr__("id", "mutated")
        except AttributeError:
            frozen_violation_caught = True
        assert frozen_violation_caught
        assert manifest.entries[0].arguments == ("--repeat", "2")
        assert manifest.entries[0].references == ("refs/baseline.bmp",)
        assert sample_manifest.coverage_state(manifest, "scripted") == "configured"

    def test_entries_for_front_end_filters_unlisted_and_disabled(self, tmp_path: Path) -> None:
        self._write_manifest(
            tmp_path,
            json.dumps(
                {
                    "project": "demo",
                    "front_ends": ["scripted", "packaged_replay"],
                    "entries": [
                        {"id": "on", "scenario": "Scenarios/one.scenario.json", "enabled": True},
                        {
                            "id": "off",
                            "scenario": "Scenarios/two.scenario.json",
                            "enabled": False,
                            "reason": "no",
                        },
                    ],
                }
            ),
        )
        manifest = sample_manifest.load_manifests(tmp_path)[0]
        scripted = sample_manifest.entries_for_front_end(manifest, "scripted")
        assert [entry.id for entry in scripted] == ["on"]
        assert sample_manifest.entries_for_front_end(manifest, "headless_editor") == ()
        assert sample_manifest.entries_for_front_end(manifest, "packaged_replay") == ()

    def test_coverage_state_reports_not_configured_and_disabled(self, tmp_path: Path) -> None:
        self._write_manifest(
            tmp_path,
            json.dumps(
                {
                    "project": "demo",
                    "front_ends": ["scripted", "packaged_replay"],
                    "entries": [
                        {
                            "id": "a",
                            "scenario": "Scenarios/one.scenario.json",
                            "enabled": True,
                        },
                        {
                            "id": "b",
                            "scenario": "Scenarios/two.scenario.json",
                            "enabled": False,
                            "reason": "off",
                        },
                    ],
                }
            ),
        )
        manifest = sample_manifest.load_manifests(tmp_path)[0]
        assert sample_manifest.coverage_state(manifest, "scripted") == "configured"
        assert sample_manifest.coverage_state(manifest, "packaged_replay") == "not_configured"
        assert sample_manifest.coverage_state(manifest, "headless_editor") == "disabled"


WEB_LANE_URL = "http://127.0.0.1:8000/index.html"
WEB_DEVICE_REPORT_FIELDS = (
    "gamepad_connected",
    "gamepad_button_observed",
    "app_focus_before",
    "app_focus_after",
    "focus_delivered_count",
)


def web_device_verdict(**overrides: object) -> dict[str, object]:
    verdict: dict[str, object] = {
        "ok": True,
        "reason": "",
        "url": WEB_LANE_URL,
        "frame_count": 60,
        "min_frames": 60,
        "booted": True,
        "console": [],
        "gamepad_connected": True,
        "gamepad_button_observed": True,
        "gamepad_axis_observed": True,
        "device_probe_ran": True,
        "app_focus_before": True,
        "app_focus_blurred": False,
        "app_focus_after": True,
        "focus_delivered_count": 2,
        "focus_delivered_count_before": 1,
        "pause_delivered_count": 1,
        "pause_delivered_count_before": 0,
    }
    verdict.update(overrides)
    return verdict


def web_device_report(**overrides: object) -> dict[str, object]:
    return verify_web.build_report(web_device_verdict(**overrides), WEB_LANE_URL, [])


def test_the_web_lane_report_carries_the_gamepad_and_focus_facts() -> None:
    report = web_device_report()
    for field in WEB_DEVICE_REPORT_FIELDS:
        assert field in verify_web.REPORT_FIELDS
        assert field in report
    assert report["gamepad_connected"] is True
    assert report["gamepad_button_observed"] is True
    assert report["app_focus_before"] is True
    assert report["app_focus_blurred"] is False
    assert report["app_focus_after"] is True
    assert report["focus_delivered_count"] == EXPECTED_FOCUS_DELIVERIES


def test_a_web_lane_without_a_connected_gamepad_fails_the_gamepad_contract() -> None:
    report = web_device_report(gamepad_connected=False)
    reason = verify_web.gamepad_failure_reason(report)
    assert reason is not None
    assert "gamepad" in reason


def test_a_web_lane_without_an_observed_gamepad_button_fails_the_gamepad_contract() -> None:
    report = web_device_report(gamepad_button_observed=False)
    reason = verify_web.gamepad_failure_reason(report)
    assert reason is not None
    assert "button" in reason


def test_a_web_lane_without_an_observed_gamepad_axis_fails_the_gamepad_contract() -> None:
    report = web_device_report(gamepad_axis_observed=False)
    reason = verify_web.gamepad_failure_reason(report)
    assert reason is not None
    assert "axis" in reason


def test_a_web_lane_that_never_blurred_fails_the_focus_contract() -> None:
    report = web_device_report(app_focus_blurred=None)
    reason = verify_web.focus_failure_reason(report)
    assert reason is not None
    assert "application_is_focused" in reason


def test_a_web_lane_that_never_refocused_fails_the_focus_contract() -> None:
    report = web_device_report(app_focus_after=False)
    reason = verify_web.focus_failure_reason(report)
    assert reason is not None
    assert "application_is_focused" in reason


def test_a_web_lane_whose_focus_delivery_count_did_not_increase_fails() -> None:
    report = web_device_report(focus_delivered_count=1, focus_delivered_count_before=1)
    reason = verify_web.focus_failure_reason(report)
    assert reason is not None
    assert "focus delivery count" in reason


def test_a_web_lane_whose_pause_delivery_count_did_not_increase_fails() -> None:
    report = web_device_report(pause_delivered_count=0, pause_delivered_count_before=0)
    reason = verify_web.pause_failure_reason(report)
    assert reason is not None
    assert "pause delivery count" in reason


def test_the_web_lane_failures_name_the_gamepad_focus_and_pause_checks() -> None:
    broken = web_device_report(
        gamepad_connected=False,
        app_focus_blurred=None,
        pause_delivered_count=0,
    )
    labels = [label for label, _reason in verify_web.lane_failures(broken, packaged=True)]
    assert "web-gamepad" in labels
    assert "web-focus" in labels
    assert "web-pause" in labels
    passing = [
        label for label, _reason in verify_web.lane_failures(web_device_report(), packaged=True)
    ]
    assert "web-gamepad" not in passing
    assert "web-focus" not in passing
    assert "web-pause" not in passing


def test_the_web_self_check_does_not_gate_the_gamepad_and_focus_facts() -> None:
    broken = web_device_report(
        gamepad_connected=False,
        app_focus_blurred=None,
        pause_delivered_count=0,
    )
    labels = [label for label, _reason in verify_web.lane_failures(broken, packaged=False)]
    assert "web-gamepad" not in labels
    assert "web-focus" not in labels
    assert "web-pause" not in labels
