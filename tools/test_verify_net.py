from __future__ import annotations

import json
from typing import TYPE_CHECKING
from unittest import mock

from tools import verify_net

if TYPE_CHECKING:
    from pathlib import Path


def _engine_event(tag: str) -> dict[str, object]:
    return {
        "kind": verify_net.SIMULATOR_ALTERATION_EVENT_KIND,
        "a": 0,
        "b": 0,
        "payload": tag.encode("utf-8").hex(),
    }


def test_the_engine_tags_are_read_from_the_engines_own_events() -> None:
    participant = {
        "events": [
            {"kind": 2, "a": 1, "b": 1, "payload": ""},
            _engine_event("sim:delayed:250"),
            _engine_event("sim:dropped"),
        ]
    }
    tags = verify_net.engine_alteration_tags(participant)
    assert tags == ["sim:delayed:250", "sim:dropped"]


def test_the_tagging_check_fails_without_an_engine_tag() -> None:
    alterations = [
        {
            "kind": "delayed",
            "tag": "",
            "engine_tags": [],
            "var_id": 2,
            "value": 11,
            "deliveries": 1,
            "delay_ms": 250,
            "observed_latency_ms": 300.0,
        }
    ]
    checks = verify_net.alteration_checks(alterations)
    tagging = next(entry for entry in checks if entry["name"] == "simulator-tagging")
    assert tagging["ok"] is False
    assert "no alteration" in tagging["detail"]


def test_the_tagging_check_passes_with_an_engine_tag() -> None:
    alterations = [
        {
            "kind": "delayed",
            "tag": "sim:delayed:250",
            "engine_tags": ["sim:delayed:250"],
            "var_id": 2,
            "value": 11,
            "deliveries": 1,
            "delay_ms": 250,
            "observed_latency_ms": 300.0,
        }
    ]
    checks = verify_net.alteration_checks(alterations)
    tagging = next(entry for entry in checks if entry["name"] == "simulator-tagging")
    assert tagging["ok"] is True
    assert "sim:delayed:250" in tagging["detail"]


def test_a_failing_check_makes_the_lane_report_not_ok(tmp_path: Path) -> None:
    report_path = tmp_path / "report.json"
    with mock.patch.object(verify_net, "REPORT_PATH", report_path):
        checks = [verify_net.check("fixture-project", "the fixture is missing", ok=False)]
        code = verify_net.finish(checks, "the net fixture is missing", 0.0)
    assert code == 1
    report = json.loads(report_path.read_text(encoding="utf-8"))
    assert report["ok"] is False


def test_a_lane_over_its_budget_is_not_ok(tmp_path: Path) -> None:
    report_path = tmp_path / "report.json"
    with (
        mock.patch.object(verify_net, "REPORT_PATH", report_path),
        mock.patch.object(verify_net, "LANE_BUDGET_SECONDS", 0.0),
    ):
        checks = [verify_net.check("fixture-project", "the fixture is present", ok=True)]
        code = verify_net.finish(checks, "", 0.0)
    assert code == 1
    report = json.loads(report_path.read_text(encoding="utf-8"))
    assert report["ok"] is False
    budget = next(entry for entry in report["checks"] if entry["name"] == "lane-budget")
    assert budget["ok"] is False
