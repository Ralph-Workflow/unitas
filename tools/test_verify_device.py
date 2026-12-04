from __future__ import annotations

import contextlib
import io
import json
import math
import os
import struct
import subprocess
import wave
from typing import TYPE_CHECKING
from unittest import mock

from tools import verify_device

if TYPE_CHECKING:
    from collections.abc import Callable, Sequence
    from pathlib import Path

DEVICE_LINE = (
    "device_verify=ok reference=tools/approved_gpu_reference.bmp size=320x240 "
    "frames_presented=240 mean_error=0.0000 tolerance=4.0000 audio_active=true "
    'audio_status="active" audio_frames=240 audio_underflow_frames=0 '
    "final_pos=(1.000,0.500,2.000) "
    'canvas=true canvas_texts="Score 0 | Combo x1 | Time 0.0" shadow=true'
)
GAME_SCORE = 2
BAD_CLI_EXIT_CODE = 2
SUSTAINED_FPS = 34.2
AUDIO_UNDERFLOW_FRAMES = 512
BUILD_GATE_EXIT_CODE = 101
CONTROL_FRAMES = 30
CHIME_SAMPLE_RATE = 48_000
CHIME_LEAD_IN_SECONDS = 0.5
CHIME_TONE_SECONDS = 0.25
CHIME_TEST_SECONDS = 1.0
CHIME_TONE_AMPLITUDE = 0.5
PICKUP_FRAME = 30
DEVICE_LANE_CHECKS = (
    "build-gates",
    "stage-bundle",
    "capture-gpu-frame",
    "reference-compare",
    "device-verify",
    "device-contract",
    "game-progress",
    "sustained-fps",
    "device-audio",
    "audio-underflow",
    "control-stdio",
    "package-device-gates",
)
DEVICE_LANE_OUTPUT = "\n".join(
    (
        DEVICE_LINE,
        f"Pickup collected score {GAME_SCORE}",
        f"collect chime played pickup_frame={PICKUP_FRAME}",
        "sustained_fps=34.2",
    )
)
REFERENCE_SUMMARY = "mean channel error 0.0000 within tolerance 4.0000"


def write_capture(
    path: Path,
    tone_hz: float | None,
    lead_in: float = CHIME_LEAD_IN_SECONDS,
    tone_seconds: float = CHIME_TONE_SECONDS,
) -> None:
    count = int(CHIME_SAMPLE_RATE * CHIME_TEST_SECONDS)
    if tone_hz is not None:
        count = max(count, round((lead_in + tone_seconds) * CHIME_SAMPLE_RATE))
    samples = [0.0] * count
    if tone_hz is not None:
        start = round(lead_in * CHIME_SAMPLE_RATE)
        window = round(tone_seconds * CHIME_SAMPLE_RATE)
        for index in range(start, start + window):
            phase = 2.0 * math.pi * tone_hz * index / CHIME_SAMPLE_RATE
            samples[index] = CHIME_TONE_AMPLITUDE * math.sin(phase)
    frames = struct.pack(f"<{count}h", *(int(value * 32767) for value in samples))
    with wave.open(str(path), "wb") as handle:
        handle.setnchannels(1)
        handle.setsampwidth(2)
        handle.setframerate(CHIME_SAMPLE_RATE)
        handle.writeframes(frames)


def assert_control_check_error(action: Callable[[], object], fragment: str) -> None:
    caught: str | None = None
    try:
        action()
    except verify_device.ControlCheckError as error:
        caught = str(error)
    assert caught is not None
    assert fragment in caught


def test_the_device_report_carries_the_generic_canvas_facts() -> None:
    report = verify_device.parse_device_report(DEVICE_LINE)
    assert report is not None
    assert report["canvas"] == "true"
    assert report["canvas_texts"] == "Score 0 | Combo x1 | Time 0.0"
    assert report["shadow"] == "true"
    assert "score" not in report
    assert "won" not in report
    assert "hud" not in report


def test_the_collected_chime_frame_is_read_from_the_player_log() -> None:
    lines = ["collect chime played pickup_frame=42", "unrelated output"]
    assert verify_device.pickup_frames(lines) == [42]
    assert verify_device.pickup_frames(["nothing here"]) == []


def test_a_silent_capture_fails_the_chime_check(tmp_path: Path) -> None:
    capture = tmp_path / "silent.wav"
    write_capture(capture, None)
    reason, summary = verify_device.chime_capture_reason(capture, PICKUP_FRAME)
    assert reason is not None
    assert "no collect chime" in reason
    assert summary == ""


def test_a_capture_carrying_the_chime_band_at_the_pickup_passes_the_chime_check(
    tmp_path: Path,
) -> None:
    capture = tmp_path / "chime.wav"
    write_capture(capture, verify_device.CHIME_TONE_FREQUENCY_HZ)
    reason, summary = verify_device.chime_capture_reason(capture, PICKUP_FRAME)
    assert reason is None
    assert "audio energy" in summary


def test_a_bed_tone_alone_fails_even_when_it_louder_spans_the_pickup(
    tmp_path: Path,
) -> None:
    capture = tmp_path / "bed.wav"
    write_capture(capture, 220.0, lead_in=0.0, tone_seconds=0.75)
    reason, _summary = verify_device.chime_capture_reason(capture, PICKUP_FRAME)
    assert reason is not None
    assert "no collect chime" in reason


def test_a_capture_whose_chime_arrives_after_the_pickup_window_fails(
    tmp_path: Path,
) -> None:
    capture = tmp_path / "late.wav"
    beyond = (
        (PICKUP_FRAME - 1) / 60.0 + verify_device.CHIME_TONE_SEARCH_SECONDS + CHIME_TONE_SECONDS
    )
    write_capture(capture, verify_device.CHIME_TONE_FREQUENCY_HZ, lead_in=beyond)
    reason, _summary = verify_device.chime_capture_reason(capture, PICKUP_FRAME)
    assert reason is not None
    assert "no collect chime" in reason


def test_a_missing_capture_fails_the_chime_check(tmp_path: Path) -> None:
    reason, summary = verify_device.chime_capture_reason(tmp_path / "absent.wav", PICKUP_FRAME)
    assert reason is not None
    assert "wrote no audio capture" in reason
    assert summary == ""


def test_the_canvas_texts_split_on_the_reported_separator() -> None:
    report = verify_device.parse_device_report(DEVICE_LINE)
    assert report is not None
    assert verify_device.canvas_texts(report) == ["Score 0", "Combo x1", "Time 0.0"]


def test_a_complete_device_report_passes_the_contract() -> None:
    report = verify_device.parse_device_report(DEVICE_LINE)
    assert report is not None
    assert report["audio_underflow_frames"] == "0"
    assert verify_device.device_failure_reason(report) is None


def test_a_device_report_without_audio_underflow_frames_fails_the_contract() -> None:
    line = DEVICE_LINE.replace(" audio_underflow_frames=0", "")
    reason = verify_device.device_failure_reason(verify_device.parse_device_report(line))
    assert reason is not None
    assert "audio_underflow_frames" in reason


def test_a_device_report_without_the_canvas_fails_the_contract() -> None:
    line = DEVICE_LINE.replace("canvas=true", "canvas=false")
    report = verify_device.parse_device_report(line)
    reason = verify_device.device_failure_reason(report)
    assert reason is not None
    assert "canvas" in reason


def test_a_device_report_without_canvas_text_fails_the_contract() -> None:
    line = DEVICE_LINE.replace('canvas_texts="Score 0 | Combo x1 | Time 0.0"', 'canvas_texts=""')
    report = verify_device.parse_device_report(line)
    reason = verify_device.device_failure_reason(report)
    assert reason is not None
    assert "canvas_texts" in reason


def test_a_device_report_without_the_shadow_fails_the_contract() -> None:
    line = DEVICE_LINE.replace("shadow=true", "shadow=false")
    report = verify_device.parse_device_report(line)
    reason = verify_device.device_failure_reason(report)
    assert reason is not None
    assert "shadow" in reason


def test_a_device_report_without_a_line_fails_the_contract() -> None:
    reason = verify_device.device_failure_reason(verify_device.parse_device_report(""))
    assert reason is not None
    assert "device verification line" in reason


def test_the_game_progress_marker_is_read_from_the_player_log() -> None:
    lines = ["Run started", "Pickup collected score 1", "Pickup collected score 2"]
    assert verify_device.game_score(lines) == GAME_SCORE
    assert verify_device.game_progress_reason(lines) is None


def test_a_player_log_without_the_progress_marker_fails_the_progress_check() -> None:
    reason = verify_device.game_progress_reason(["Run started"])
    assert reason is not None
    assert "collected pickup" in reason


def test_the_control_state_carries_the_generic_fields() -> None:
    payload = {"ok": True, "state": "playing", "frames": CONTROL_FRAMES, "script_host": "coreclr"}
    assert verify_device.control_state(payload) == CONTROL_FRAMES


def test_the_control_state_requires_the_coreclr_script_host() -> None:
    payload = {"ok": True, "state": "playing", "frames": CONTROL_FRAMES, "script_host": "none"}
    assert_control_check_error(lambda: verify_device.control_state(payload), "CoreCLR")


def test_the_control_state_requires_its_fields() -> None:
    payload = {"ok": True, "state": "playing"}
    assert_control_check_error(lambda: verify_device.control_state(payload), "frames")


def test_verify_device_main_passes_metadata_and_compare_and_fails_on_mismatch(
    tmp_path: Path,
) -> None:
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        assert verify_device.main(["verify_device.py", "--metadata"]) == 0
    assert "lane: make verify-device" in stdout.getvalue()
    ref = verify_device.DEFAULT_REFERENCE_BMP
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        assert verify_device.main(["verify_device.py", "--compare", str(ref), str(ref)]) == 0
    assert "OK verify-device (compare)" in stdout.getvalue()
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        assert (
            verify_device.main(
                ["verify_device.py", "--compare", str(tmp_path / "missing.bmp"), str(ref)]
            )
            == 1
        )
    assert "FAIL verify-device (compare)" in stderr.getvalue()
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        assert verify_device.main(["verify_device.py", "--unknown-flag"]) == BAD_CLI_EXIT_CODE
    assert "usage: verify_device.py" in stderr.getvalue()


def run_fake_device_lane(
    tmp_path: Path,
    output: str = DEVICE_LANE_OUTPUT,
    *,
    reference_ok: bool = True,
) -> tuple[int, Path]:
    report_path = tmp_path / "device-lane" / "report.json"
    audio_path = tmp_path / "device_audio.wav"
    write_capture(audio_path, verify_device.CHIME_TONE_FREQUENCY_HZ)
    reference = (reference_ok, 0.0, 0, REFERENCE_SUMMARY)
    with (
        mock.patch.object(verify_device, "REPORT_PATH", report_path),
        mock.patch.object(verify_device, "DEVICE_AUDIO_WAV", audio_path),
        mock.patch.object(verify_device, "run_build_gates", return_value=0),
        mock.patch.object(
            verify_device,
            "prepare_actual_capture",
            return_value=(0, tmp_path / "actual_gpu_frame.bmp"),
        ),
        mock.patch.object(verify_device, "compare_bmp_files", return_value=reference),
        mock.patch.object(verify_device, "run_step", return_value=(0, output)),
        mock.patch.object(verify_device, "control_stdio_check", return_value=None),
        mock.patch.object(verify_device, "run_package_device_gates", return_value=0),
        contextlib.redirect_stdout(io.StringIO()),
    ):
        exit_code = verify_device.run_device_lane()
    return exit_code, report_path


def test_the_device_lane_runs_the_player_with_an_explicit_bundle(tmp_path: Path) -> None:
    recorded: list[tuple[str, tuple[str, ...], float]] = []

    def record(label: str, command: Sequence[str], budget_seconds: float) -> tuple[int, str]:
        recorded.append((label, tuple(command), budget_seconds))
        return (0, DEVICE_LANE_OUTPUT)

    audio_path = tmp_path / "device_audio.wav"
    write_capture(audio_path, verify_device.CHIME_TONE_FREQUENCY_HZ)
    with (
        mock.patch.object(verify_device, "REPORT_PATH", tmp_path / "device-lane" / "report.json"),
        mock.patch.object(verify_device, "DEVICE_AUDIO_WAV", audio_path),
        mock.patch.object(verify_device, "run_build_gates", return_value=0),
        mock.patch.object(verify_device, "run_step", side_effect=record),
        mock.patch.object(
            verify_device,
            "compare_bmp_files",
            return_value=(True, 0.0, 0, REFERENCE_SUMMARY),
        ),
        mock.patch.object(verify_device, "control_stdio_check", return_value=None),
        mock.patch.object(verify_device, "run_package_device_gates", return_value=0),
        contextlib.redirect_stdout(io.StringIO()),
    ):
        assert verify_device.run_device_lane() == 0
    assert recorded
    labels = [label for label, _command, _budget in recorded]
    commands = [command for _label, command, _budget in recorded]
    budgets = [budget for _label, _command, budget in recorded]
    assert labels == ["stage-bundle", "capture-gpu-frame", "device-verify"]
    assert budgets == [verify_device.DEFAULT_BUDGET_SECONDS] * len(labels)
    for command in commands:
        assert "--sample" not in command
    assert any("--capture-reference" in command for command in commands)
    assert any("--verify-device" in command for command in commands)
    assert any(str(verify_device.DEVICE_BUNDLE_DIR) in command for command in commands)
    assert any(
        "--project" in command and str(verify_device.DEVICE_PROJECT) in command
        for command in commands
    )


def test_the_control_session_starts_from_the_staged_bundle() -> None:
    spawned: list[tuple[tuple[str, ...], dict[str, object]]] = []

    def fake_popen(command: list[str], **kwargs: object) -> object:
        spawned.append((tuple(command), kwargs))
        return mock.MagicMock()

    with mock.patch.object(subprocess, "Popen", side_effect=fake_popen):
        verify_device.start_control_process()
    assert spawned
    command, options = spawned[0]
    assert "--control-stdio" in command
    assert str(verify_device.DEVICE_BUNDLE_DIR) in command
    assert "--sample" not in command
    assert options["cwd"] == verify_device.REPO_ROOT
    assert options["text"] is True
    assert options["stdin"] is subprocess.PIPE
    assert options["stdout"] is subprocess.PIPE
    assert options["stderr"] is subprocess.PIPE


def test_the_device_lane_writes_a_report_with_a_line_for_every_check(tmp_path: Path) -> None:
    exit_code, report_path = run_fake_device_lane(tmp_path)
    assert exit_code == 0
    report = json.loads(report_path.read_text(encoding="utf-8"))
    assert list(report) == list(verify_device.REPORT_FIELDS)
    assert report["lane"] == "verify-device"
    assert report["ok"] is True
    assert report["reason"] == ""
    checks = report["checks"]
    assert [check["name"] for check in checks] == list(DEVICE_LANE_CHECKS)
    for check in checks:
        assert list(check) == list(verify_device.CHECK_FIELDS)
        assert check["ok"] is True


def test_the_device_lane_report_carries_the_measured_values(tmp_path: Path) -> None:
    _exit_code, report_path = run_fake_device_lane(tmp_path)
    report = json.loads(report_path.read_text(encoding="utf-8"))
    measured = {check["name"]: check for check in report["checks"]}
    assert measured["reference-compare"]["value"] == 0.0
    assert measured["reference-compare"]["threshold"] == verify_device.DEFAULT_TOLERANCE
    assert measured["sustained-fps"]["value"] == SUSTAINED_FPS
    assert measured["sustained-fps"]["threshold"] == verify_device.MIN_SUSTAINED_FPS
    assert measured["game-progress"]["value"] == GAME_SCORE


def test_a_starving_audio_stream_fails_the_lane_with_the_underflow_diagnostic(
    tmp_path: Path,
) -> None:
    output = DEVICE_LANE_OUTPUT.replace(
        "audio_underflow_frames=0", f"audio_underflow_frames={AUDIO_UNDERFLOW_FRAMES}"
    )
    exit_code, report_path = run_fake_device_lane(tmp_path, output)
    assert exit_code == 1
    report = json.loads(report_path.read_text(encoding="utf-8"))
    assert report["ok"] is False
    measured = {check["name"]: check for check in report["checks"]}
    underflow = measured["audio-underflow"]
    assert underflow["ok"] is False
    assert underflow["value"] == AUDIO_UNDERFLOW_FRAMES
    assert "starvation" in underflow["detail"]
    assert underflow["detail"] in report["reason"]


def test_a_failing_device_lane_leaves_a_report_listing_the_failing_check(tmp_path: Path) -> None:
    exit_code, report_path = run_fake_device_lane(tmp_path, reference_ok=False)
    assert exit_code == 1
    report = json.loads(report_path.read_text(encoding="utf-8"))
    assert report["ok"] is False
    assert report["reason"]
    failing = [check["name"] for check in report["checks"] if check["ok"] is False]
    assert failing == ["reference-compare"]


def test_build_gates_compile_the_player_with_the_device_profile() -> None:
    with (
        mock.patch.object(
            verify_device,
            "run_step",
            side_effect=[(0, ""), (0, ""), (101, "")],
        ) as run_step,
        mock.patch.object(verify_device, "stage_device_player_binary") as stage_player,
        mock.patch.object(verify_device, "ensure_web_target", return_value=0) as ensure_web_target,
        mock.patch.dict(os.environ, {}, clear=False),
    ):
        assert verify_device.run_build_gates() == BUILD_GATE_EXIT_CODE
        assert os.environ["UNITAS_RUNTIME_LIBRARY"] == str(
            verify_device.REPO_ROOT / "target" / "release" / "libunitas_runtime.dylib"
        )
    assert run_step.call_args_list[:2] == [
        mock.call(
            "build-player",
            (
                "cargo",
                "build",
                "--release",
                "-p",
                "unitas-build",
                "--bin",
                "unitas-player",
                "--features",
                "device",
            ),
            verify_device.BUILD_BUDGET_SECONDS,
        ),
        mock.call(
            "build-runtime-library",
            (
                "cargo",
                "build",
                "--release",
                "-p",
                "unitas-runtime",
                "--features",
                "device",
            ),
            verify_device.BUILD_BUDGET_SECONDS,
        ),
    ]
    stage_player.assert_called_once_with()
    ensure_web_target.assert_called_once_with()


def test_a_device_lane_that_stops_at_a_build_failure_still_leaves_a_report(tmp_path: Path) -> None:
    report_path = tmp_path / "device-lane" / "report.json"
    with (
        mock.patch.object(verify_device, "REPORT_PATH", report_path),
        mock.patch.object(verify_device, "run_build_gates", return_value=101),
        contextlib.redirect_stdout(io.StringIO()),
    ):
        assert verify_device.run_device_lane() == BUILD_GATE_EXIT_CODE
    report = json.loads(report_path.read_text(encoding="utf-8"))
    assert report["ok"] is False
    assert [check["name"] for check in report["checks"]] == ["build-gates"]
    assert report["checks"][0]["ok"] is False
