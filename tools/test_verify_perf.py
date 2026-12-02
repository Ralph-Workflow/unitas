from __future__ import annotations

import contextlib
import io
import json
import subprocess
from typing import TYPE_CHECKING
from unittest import mock

from tools import verify_perf

if TYPE_CHECKING:
    from pathlib import Path

FRAME_LOOP = "frame_loop_100k"
AUDIO_REFILL = "audio_refill"
PHYSICS_BINDING_CALL_OVERHEAD = "physics_binding_call_overhead"
BRIDGE_PERF_OUTPUT = (
    "measurement=scripting_call_cost value_ms=0.000204 ceiling_ms=0.000446\n"
    "measurement=playerloop_frame_allocations value_bytes=1030.400000 "
    "ceiling_bytes=6566.880000\n"
    "measurement=binding_call_overhead value_ms=0.001131 ceiling_ms=0.000230\n"
    "measurement=physics_binding_call_overhead value_ms=0.000500 ceiling_ms=0.001000\n"
)
PHYSICS_CEILING_MS = 0.001
PHYSICS_UNDER_CEILING_MS = 0.0005
PHYSICS_OVER_CEILING_MS = 0.9
MEASURED_VALUE = 1.0
MEASURED_CEILING = 8.4
CONTENDED_VALUE = 500.0
CONTENDED_CEILING = 176.0
CONTENDED_SHARE = 0.75
QUIET_VALUE = 300.0
QUIET_SHARE = 0.0
ADJUSTED_VALUE = 125.0
ALLOCATION_VALUE = 1024.0
ALLOCATION_CEILING = 512.0
ALLOCATION_SHARE = 0.9
NO_MEASUREMENT_REASON = "the test printed no parseable measurement line"
DISCOUNT_MEASURED = 400.0
DISCOUNT_SHARE = 0.75
DISCOUNT_QUARTER = 100.0
DISCOUNT_HALF = 200.0
DISCOUNT_FULL = 400.0
RE_MEASURE_CALLS = 2
SINGLE_CALL = 1
CEILING_EXIT_CODE = 101.0


def test_the_lane_registers_the_storage_backed_music_refill_measurement() -> None:
    registered = dict(verify_perf.MEASUREMENTS)
    assert AUDIO_REFILL in registered
    command = registered[AUDIO_REFILL]
    assert command[:6] == (
        "cargo",
        "test",
        "-p",
        "unitas-audio",
        "--test",
        "perf_audio_refill",
    )
    assert "--ignored" in command


def test_the_lane_registers_the_physics_binding_call_measurement() -> None:
    registered = dict(verify_perf.MEASUREMENTS)
    assert PHYSICS_BINDING_CALL_OVERHEAD in registered
    assert registered[PHYSICS_BINDING_CALL_OVERHEAD] == (verify_perf.BRIDGE_TESTS, "--perf")


def test_the_lane_accepts_an_under_ceiling_physics_binding_call_measurement() -> None:
    completed = subprocess.CompletedProcess(
        args=("bridge",),
        returncode=0,
        stdout=BRIDGE_PERF_OUTPUT,
        stderr="",
    )
    with mock.patch("subprocess.run", return_value=completed):
        check, failed = verify_perf.run_lane_measurement(
            PHYSICS_BINDING_CALL_OVERHEAD,
            ("bridge",),
            {},
        )
    assert failed is False
    assert check["ok"] is True
    assert check["value"] == PHYSICS_UNDER_CEILING_MS
    assert check["threshold"] == PHYSICS_CEILING_MS


def test_the_lane_rejects_an_over_ceiling_physics_binding_call_measurement() -> None:
    completed = subprocess.CompletedProcess(
        args=("bridge",),
        returncode=0,
        stdout=BRIDGE_PERF_OUTPUT.replace(
            f"value_ms={PHYSICS_UNDER_CEILING_MS:.6f}",
            f"value_ms={PHYSICS_OVER_CEILING_MS:.6f}",
        ),
        stderr="",
    )
    with mock.patch("subprocess.run", return_value=completed) as run:
        check, failed = verify_perf.run_lane_measurement(
            PHYSICS_BINDING_CALL_OVERHEAD,
            ("bridge",),
            {},
        )
    bridge_runs = [call for call in run.call_args_list if call.args[0] == ["bridge"]]
    assert len(bridge_runs) == RE_MEASURE_CALLS
    assert failed is True
    assert check["ok"] is False
    assert check["threshold"] == PHYSICS_CEILING_MS
    assert "breaches" in str(check["detail"])


def test_a_breach_on_an_uncontended_host_fails_the_measurement() -> None:
    with mock.patch.object(
        verify_perf,
        "run_measurement",
        return_value=((QUIET_VALUE, CONTENDED_CEILING, QUIET_SHARE), ""),
    ):
        check, failed = verify_perf.run_lane_measurement(FRAME_LOOP, ("cargo",), {})
    assert failed is True
    assert check["ok"] is False
    assert check["value"] == QUIET_VALUE
    assert check["threshold"] == CONTENDED_CEILING
    assert "breaches" in str(check["detail"])


def test_the_contention_discount_cannot_discount_a_measurement_below_a_quarter() -> None:
    assert verify_perf.MAX_CONTENTION_DISCOUNT == DISCOUNT_SHARE
    assert verify_perf.judged_value(DISCOUNT_MEASURED, 1.0, "ms") == DISCOUNT_QUARTER
    assert verify_perf.judged_value(DISCOUNT_MEASURED, DISCOUNT_SHARE, "ms") == DISCOUNT_QUARTER
    assert verify_perf.judged_value(DISCOUNT_MEASURED, 0.5, "ms") == DISCOUNT_HALF
    assert verify_perf.judged_value(DISCOUNT_MEASURED, 0.0, "ms") == DISCOUNT_FULL


def test_a_breach_explained_by_host_contention_passes_and_records_the_share() -> None:
    with mock.patch.object(
        verify_perf,
        "run_measurement",
        return_value=((CONTENDED_VALUE, CONTENDED_CEILING, CONTENDED_SHARE), ""),
    ):
        check, failed = verify_perf.run_lane_measurement(FRAME_LOOP, ("cargo",), {})
    assert failed is False
    assert check["ok"] is True
    assert check["value"] == ADJUSTED_VALUE
    assert check["threshold"] == CONTENDED_CEILING
    assert check["contention_share"] == CONTENDED_SHARE


def test_a_breached_measurement_is_re_measured_exactly_once() -> None:
    with mock.patch.object(
        verify_perf,
        "run_measurement",
        return_value=((QUIET_VALUE, CONTENDED_CEILING, QUIET_SHARE), ""),
    ) as run:
        check, failed = verify_perf.run_lane_measurement(FRAME_LOOP, ("cargo",), {})
    assert run.call_count == RE_MEASURE_CALLS
    assert failed is True
    assert check["ok"] is False


def test_a_measurement_without_a_measurement_line_fails_without_a_re_measure() -> None:
    with mock.patch.object(
        verify_perf,
        "run_measurement",
        return_value=(None, NO_MEASUREMENT_REASON),
    ) as run:
        check, failed = verify_perf.run_lane_measurement(FRAME_LOOP, ("cargo",), {})
    assert run.call_count == SINGLE_CALL
    assert failed is True
    assert check["detail"] == NO_MEASUREMENT_REASON


def test_the_allocation_measurement_is_judged_on_its_raw_value() -> None:
    with mock.patch.object(
        verify_perf,
        "run_measurement",
        return_value=((ALLOCATION_VALUE, ALLOCATION_CEILING, ALLOCATION_SHARE), ""),
    ):
        check, failed = verify_perf.run_lane_measurement(
            verify_perf.PLAYERLOOP_FRAME_ALLOCATIONS,
            ("cargo",),
            {},
        )
    assert failed is True
    assert check["value"] == ALLOCATION_VALUE


def test_a_measurement_test_that_failed_its_own_ceiling_reports_the_measured_value() -> None:
    completed = subprocess.CompletedProcess(
        args=("cargo",),
        returncode=101,
        stdout="measurement=frame_loop_100k value_ms=500.000 ceiling_ms=176.000\n",
        stderr="",
    )
    with mock.patch("subprocess.run", return_value=completed):
        measurement, reason = verify_perf.run_measurement(FRAME_LOOP, ("cargo",), 300.0, {})
    assert reason == ""
    assert measurement is not None
    assert measurement[0] == CONTENDED_VALUE
    assert measurement[1] == CONTENDED_CEILING
    assert measurement[3] == CEILING_EXIT_CODE


def test_a_measurement_test_that_failed_without_breaching_its_ceiling_fails() -> None:
    completed = subprocess.CompletedProcess(
        args=("cargo",),
        returncode=101,
        stdout="measurement=frame_loop_100k value_ms=100.000 ceiling_ms=176.000\n",
        stderr="Error: the scene holds no entities\n",
    )
    with mock.patch("subprocess.run", return_value=completed):
        measurement, reason = verify_perf.run_measurement(FRAME_LOOP, ("cargo",), 300.0, {})
    assert measurement is None
    assert "exited 101" in reason


def test_the_lane_report_records_the_contention_share_of_every_measurement(tmp_path: Path) -> None:
    report_path = tmp_path / "perf-lane" / "report.json"
    with (
        mock.patch.object(verify_perf, "REPORT_PATH", report_path),
        mock.patch.object(verify_perf, "run_step", return_value=0),
        mock.patch.object(verify_perf, "stage_device_player", return_value=True),
        mock.patch.object(
            verify_perf,
            "run_measurement",
            return_value=((MEASURED_VALUE, MEASURED_CEILING, CONTENDED_SHARE), ""),
        ),
        contextlib.redirect_stdout(io.StringIO()),
    ):
        exit_code = verify_perf.main(["verify_perf.py"])
    assert exit_code == 0
    report = json.loads(report_path.read_text(encoding="utf-8"))
    measured = {check["name"]: check for check in report["checks"]}
    for name, _command in verify_perf.MEASUREMENTS:
        assert measured[name]["contention_share"] == CONTENDED_SHARE
