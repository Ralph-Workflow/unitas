from __future__ import annotations

import contextlib
import json
import math
import queue
import re
import shutil
import struct
import subprocess
import sys
import threading
import time
import wave
from pathlib import Path
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from collections.abc import Sequence

REPO_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_REFERENCE_BMP = REPO_ROOT / "tools" / "approved_gpu_reference.bmp"
DEFAULT_TOLERANCE = 4.0
TOLERANCE_EPSILON = 1e-6
DEFAULT_BUDGET_SECONDS = 120.0
BUILD_BUDGET_SECONDS = 600.0
TARGET_LIST_TIMEOUT_SECONDS = 30.0
PCM_SAMPLE_WIDTH_BYTES = 2
BMP_HEADER_SIZE = 54
BMP_MIN_DIB_HEADER_SIZE = 40
BMP_BPP_24 = 24
DEVICE_FRAMES = 240
COMPARE_ARG_COUNT = 3
COMPARE_WITH_TOLERANCE_ARG_COUNT = 5
ACTUAL_ARG_COUNT = 2
MIN_SUSTAINED_FPS = 30.0
CONTROL_STDIO_KEY_W = ord("w")
CONTROL_STDIO_KEY_D = ord("d")
CONTROL_STDIO_CHUNK_FRAMES = 30
CONTROL_STDIO_MAX_FRAMES = 300
CONTROL_STDIO_BUDGET_SECONDS = 90.0
CONTROL_STDIO_STOP_TIMEOUT_SECONDS = 5.0
CONTROL_STATE_FIELDS = ("frames", "script_host")
CANVAS_TEXT_SEPARATOR = " | "
GAME_SCORE_PATTERN = re.compile(r"Pickup collected score (\d+)")
GAME_CHIME_PATTERN = re.compile(r"collect chime played pickup_frame=(\d+)")
LANE_DIR = REPO_ROOT / "target" / "device-lane"
REPORT_PATH = LANE_DIR / "report.json"
DEVICE_PROJECT = REPO_ROOT / "samples" / "marble-rush"
DEVICE_BUNDLE_DIR = LANE_DIR / "bundle"
REPORT_FIELDS: tuple[str, ...] = ("lane", "ok", "checks", "reason")
CHECK_FIELDS: tuple[str, ...] = ("name", "ok", "value", "threshold", "detail")
ACTUAL_CAPTURE_PATH = LANE_DIR / "actual_gpu_frame.bmp"
DEVICE_AUDIO_WAV = LANE_DIR / "device_audio.wav"
PCM_SAMPLE_WIDTH_BYTES = 2
GAME_FRAME_RATE = 60
CHIME_TONE_FREQUENCY_HZ = 875.0
CHIME_TONE_SAMPLE_RATE = 8000
CHIME_WINDOW_SECONDS = 0.05
CHIME_TONE_ENERGY_FLOOR = 0.004
CHIME_TONE_SEARCH_SECONDS = 3.0
PLAYER_BINARY = REPO_ROOT / "target" / "debug" / "unitas-player"
WEB_TARGET = "wasm32-unknown-unknown"
WEB_CHECK_PACKAGE = "unitas-render"
WEB_RUNTIME_PACKAGE = "unitas-runtime"
POLICY_CITATION = "docs/ralph-workflow-policy/verification-policy.md § Gate lanes"
TIMEOUT_CITATION = "docs/ralph-workflow-policy/verification-policy.md § Default requirements"
DEVICE_PACKAGES: tuple[str, ...] = (
    "unitas-audio",
    "unitas-runtime",
    "unitas-build",
)

LANE_METADATA: tuple[tuple[str, str], ...] = (
    ("owner", "presentation"),
    ("trigger", "every milestone touching presentation"),
    ("lane", "make verify-device"),
    ("evidence", "lane exit status and captured GPU/audio/input artifacts"),
    ("review", "when the player gains a new platform"),
)

DEVICE_REPORT_FIELDS: tuple[tuple[str, str], ...] = (
    ("size", r"size=(\d+x\d+)"),
    ("frames_presented", r"frames_presented=(\d+)"),
    ("mean_error", r"mean_error=([0-9.]+)"),
    ("tolerance", r"tolerance=([0-9.]+)"),
    ("audio_active", r"audio_active=(true|false)"),
    ("audio_frames", r"audio_frames=(\d+)"),
    ("audio_underflow_frames", r"audio_underflow_frames=(\d+)"),
    ("canvas", r"canvas=(true|false)"),
    ("canvas_texts", r'canvas_texts="([^"]*)"'),
    ("shadow", r"shadow=(true|false)"),
)

SUSTAINED_FPS_PATTERN = re.compile(r"^sustained_fps=([0-9]+(?:\.[0-9]+)?)", re.MULTILINE)


def help_text() -> str:
    metadata_lines = [f"  {key}: {value}" for key, value in LANE_METADATA]
    usage = (
        "usage: verify_device.py [--help] [--metadata] [--actual <capture.bmp>]\n"
        "       verify_device.py --compare <actual.bmp> <reference.bmp> [--tolerance <float>]"
    )
    return "\n".join(
        [
            usage,
            "lane metadata:",
            *metadata_lines,
        ]
    )


def metadata_text() -> str:
    return "\n".join(f"{key}: {value}" for key, value in LANE_METADATA)


def check_line(
    name: str,
    *,
    ok: bool,
    value: float | str | None = None,
    threshold: float | None = None,
    detail: str = "",
) -> dict[str, object]:
    return {
        "name": name,
        "ok": ok,
        "value": value,
        "threshold": threshold,
        "detail": detail,
    }


def build_report(
    checks: list[dict[str, object]],
    reason: str,
    *,
    ok: bool,
) -> dict[str, object]:
    return {
        "lane": "verify-device",
        "ok": ok,
        "checks": checks,
        "reason": reason,
    }


def write_report(report: dict[str, object]) -> None:
    REPORT_PATH.parent.mkdir(parents=True, exist_ok=True)
    REPORT_PATH.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


def parse_bmp_rgb(data: bytes) -> tuple[int, int, list[tuple[int, int, int]]]:
    if len(data) < BMP_HEADER_SIZE or data[:2] != b"BM":
        message = "invalid BMP header signature"
        raise ValueError(message)
    pixel_offset = struct.unpack_from("<I", data, 10)[0]
    dib_size = struct.unpack_from("<I", data, 14)[0]
    if dib_size < BMP_MIN_DIB_HEADER_SIZE:
        message = f"unsupported BMP DIB header size {dib_size}"
        raise ValueError(message)
    width, raw_height = struct.unpack_from("<ii", data, 18)
    planes, bpp = struct.unpack_from("<HH", data, 26)
    compression = struct.unpack_from("<I", data, 30)[0]
    if planes != 1 or bpp != BMP_BPP_24 or compression != 0:
        message = f"unsupported BMP format planes={planes} bpp={bpp} compression={compression}"
        raise ValueError(message)
    if width <= 0 or raw_height == 0:
        message = f"invalid BMP dimensions {width}x{raw_height}"
        raise ValueError(message)
    top_down = raw_height < 0
    height = abs(raw_height)
    row_stride = ((width * 3) + 3) & ~3
    required_size = pixel_offset + (row_stride * height)
    if len(data) < required_size:
        message = f"truncated BMP payload: {len(data)} < {required_size}"
        raise ValueError(message)
    pixels: list[tuple[int, int, int]] = [(0, 0, 0)] * (width * height)
    for row_index in range(height):
        src_row = row_index if top_down else (height - 1 - row_index)
        row_start = pixel_offset + (src_row * row_stride)
        for col_index in range(width):
            offset = row_start + (col_index * 3)
            blue = data[offset]
            green = data[offset + 1]
            red = data[offset + 2]
            pixels[(row_index * width) + col_index] = (red, green, blue)
    return (width, height, pixels)


def compare_bmp_files(
    actual_path: Path,
    reference_path: Path,
    tolerance: float = DEFAULT_TOLERANCE,
) -> tuple[bool, float, int, str]:
    if not actual_path.is_file():
        return (False, 0.0, 0, f"captured image missing at {actual_path}")
    if not reference_path.is_file():
        return (False, 0.0, 0, f"approved reference missing at {reference_path}")
    try:
        actual_w, actual_h, actual_pixels = parse_bmp_rgb(actual_path.read_bytes())

        ref_w, ref_h, ref_pixels = parse_bmp_rgb(reference_path.read_bytes())
    except (OSError, ValueError) as error:
        return (False, 0.0, 0, f"BMP parse error: {error}")
    if (actual_w, actual_h) != (ref_w, ref_h):
        return (
            False,
            0.0,
            0,
            f"dimension mismatch: actual {actual_w}x{actual_h} vs reference {ref_w}x{ref_h}",
        )
    total_diff = 0
    max_diff = 0
    channel_count = len(actual_pixels) * 3
    for actual_rgb, ref_rgb in zip(actual_pixels, ref_pixels, strict=True):
        for actual_c, ref_c in zip(actual_rgb, ref_rgb, strict=True):
            diff = abs(actual_c - ref_c)
            total_diff += diff
            max_diff = max(max_diff, diff)
    mean_error = (total_diff / channel_count) if channel_count > 0 else 0.0
    if mean_error > tolerance:
        summary = (
            f"mean channel error {mean_error:.4f} exceeds tolerance "
            f"{tolerance:.4f} (max_diff={max_diff})"
        )
        return (False, mean_error, max_diff, summary)
    summary = (
        f"mean channel error {mean_error:.4f} within tolerance "
        f"{tolerance:.4f} (max_diff={max_diff})"
    )
    return (True, mean_error, max_diff, summary)


def run_step(
    label: str,
    command: Sequence[str],
    budget_seconds: float,
) -> tuple[int, str]:
    started = time.monotonic()
    try:
        completed = subprocess.run(
            list(command),
            cwd=REPO_ROOT,
            check=False,
            timeout=budget_seconds,
            capture_output=True,
            text=True,
            errors="replace",
        )
    except subprocess.TimeoutExpired:
        elapsed = time.monotonic() - started
        sys.stderr.write(
            f"FAIL verify-device ({label}): timed out after {elapsed:.2f}s "
            f"(budget {budget_seconds:.0f}s); a slow check is a defect to diagnose, "
            f"never a budget to raise ({TIMEOUT_CITATION})\n"
        )
        return (1, "")
    elapsed = time.monotonic() - started
    output = completed.stdout + completed.stderr
    if output:
        sys.stdout.write(output if output.endswith("\n") else output + "\n")
    sys.stdout.write(f"device-step {label} took {elapsed:.2f}s (exit {completed.returncode})\n")
    if completed.returncode != 0:
        cmd_str = " ".join(command)
        sys.stderr.write(
            f"FAIL verify-device ({label}): command {cmd_str} exited "
            f"{completed.returncode}; every declared profile must pass hard "
            f"when run ({POLICY_CITATION})\n"
        )
    return (completed.returncode, output)


def parse_device_report(output: str) -> dict[str, str] | None:
    line = next(
        (line for line in output.splitlines() if line.startswith("device_verify=ok")),
        None,
    )
    if line is None:
        return None
    report: dict[str, str] = {}
    for name, pattern in DEVICE_REPORT_FIELDS:
        match = re.search(pattern, line)
        if match is not None:
            report[name] = match.group(1)
    return report


def parse_sustained_fps(output: str) -> float | None:
    match = SUSTAINED_FPS_PATTERN.search(output)
    if match is None:
        return None
    return float(match.group(1))


def sustained_fps_below_floor_reason(sustained_fps: float) -> str | None:
    if sustained_fps < MIN_SUSTAINED_FPS:
        return (
            f"sustained {sustained_fps:.1f} FPS is below the interactive floor "
            f"{MIN_SUSTAINED_FPS:.1f}"
        )
    return None


def sustained_fps_measurement(output: str) -> tuple[str, str | None]:
    sustained_fps = parse_sustained_fps(output)
    if sustained_fps is None:
        return "unknown", "the window reported no sustained FPS measurement"
    return f"{sustained_fps:.1f}", sustained_fps_below_floor_reason(sustained_fps)


def device_failure_reason(report: dict[str, str] | None) -> str | None:
    if report is None:
        return "the player reported no device verification line"
    missing = [name for name, _pattern in DEVICE_REPORT_FIELDS if name not in report]
    if missing:
        names = ", ".join(missing)
        return (
            f"the device verification line lacks fields: {names}; "
            "contract C3 requires size, frames_presented, mean_error, tolerance, "
            "audio_active, audio_frames, audio_underflow_frames, canvas, canvas_texts, "
            "and shadow"
        )
    frames = int(report["frames_presented"])
    tolerance = float(report["tolerance"])
    mean_error = float(report["mean_error"])
    audio_frames = int(report["audio_frames"])
    checks: tuple[tuple[bool, str], ...] = (
        (frames < 1, f"the window presented {frames} frames; at least 1 is required"),
        (
            abs(tolerance - DEFAULT_TOLERANCE) > TOLERANCE_EPSILON,
            f"the player compared at tolerance {tolerance:.4f}; "
            f"the lane declares {DEFAULT_TOLERANCE:.4f}",
        ),
        (
            mean_error > tolerance,
            f"GPU frame mean channel error {mean_error:.4f} exceeds tolerance {tolerance:.4f}",
        ),
        (
            report["audio_active"] != "true",
            "the default audio output device was not active",
        ),
        (
            audio_frames < 1,
            f"the mixed audio pushed {audio_frames} frames to the audio device; "
            "at least 1 is required",
        ),
        (
            report["canvas"] != "true",
            "the uGUI canvas did not render on the windowed surface (canvas=false); "
            "the canvas content must be part of the presented frame, not only of the capture",
        ),
        (
            not report["canvas_texts"].strip(),
            "the uGUI canvas carried no text (canvas_texts is empty); "
            "the game's readout must be part of the presented frame per contract C3",
        ),
        (
            report["shadow"] != "true",
            "the windowed frame was presented with shadows disabled (shadow=false); "
            "the bundled player must resolve the project quality settings for its target group",
        ),
    )
    for failed, reason in checks:
        if failed:
            return reason
    return None


def canvas_texts(report: dict[str, str] | None) -> list[str]:
    if report is None:
        return []
    return [text for text in report.get("canvas_texts", "").split(CANVAS_TEXT_SEPARATOR) if text]


def game_score(lines: Sequence[str]) -> int | None:
    score: int | None = None
    for line in lines:
        match = GAME_SCORE_PATTERN.search(line)
        if match is None:
            continue
        value = int(match.group(1))
        if score is None or value > score:
            score = value
    return score


def game_progress_reason(lines: Sequence[str]) -> str | None:
    score = game_score(lines)
    if score is None:
        return (
            "the player's log output carries no collected pickup; "
            "the synthetic input events did not reach the sample game"
        )
    if score < 1:
        return f"the sample game reports a score of {score}; at least 1 is required"
    return None


def pickup_frames(lines: Sequence[str]) -> list[int]:
    frames: list[int] = []
    for line in lines:
        match = GAME_CHIME_PATTERN.search(line)
        if match is not None:
            frames.append(int(match.group(1)))
    return frames


def read_wav_mono(path: Path) -> tuple[int, list[float]]:
    with wave.open(str(path), "rb") as handle:
        channels = handle.getnchannels()
        sample_rate = handle.getframerate()
        width = handle.getsampwidth()
        raw = handle.readframes(handle.getnframes())
    if width != PCM_SAMPLE_WIDTH_BYTES:
        message = f"unsupported sample width {width} bytes"
        raise ValueError(message)
    count = len(raw) // PCM_SAMPLE_WIDTH_BYTES
    values = struct.unpack(f"<{count}h", raw[: count * PCM_SAMPLE_WIDTH_BYTES])
    if channels == 1:
        return sample_rate, [value / 32768.0 for value in values]
    mono: list[float] = []
    for index in range(count // channels):
        start = index * channels
        mono.append(sum(values[start : start + channels]) / (channels * 32768.0))
    return sample_rate, mono


def window_energy(samples: Sequence[float]) -> float:
    if not samples:
        return 0.0
    return math.sqrt(sum(sample * sample for sample in samples) / len(samples))


def tone_energy_at(samples: Sequence[float], sample_rate: int, frequency_hz: float) -> float:
    if not samples or sample_rate <= 0:
        return 0.0
    omega = 2.0 * math.pi * frequency_hz / sample_rate
    coefficient = 2.0 * math.cos(omega)
    s_prev = 0.0
    s_prev2 = 0.0
    for sample in samples:
        s = sample + coefficient * s_prev - s_prev2
        s_prev2 = s_prev
        s_prev = s
    power = s_prev2 * s_prev2 + s_prev * s_prev - coefficient * s_prev * s_prev2
    count = len(samples)
    return math.sqrt(max(power, 0.0)) / count


def chime_window_finding(
    samples: Sequence[float],
    sample_rate: int,
    pickup_frame: int,
    frames_presented: int | None = None,
) -> tuple[str | None, str]:
    if frames_presented is not None and frames_presented > 0 and samples:
        samples_per_frame = len(samples) / frames_presented
    else:
        samples_per_frame = sample_rate / GAME_FRAME_RATE
    window = round(CHIME_WINDOW_SECONDS * sample_rate)
    lead_in = max(0, round((pickup_frame - 1) * samples_per_frame))
    chime_end = round((pickup_frame + 1) * samples_per_frame) + window
    if chime_end > len(samples):
        return (
            f"the device audio capture holds {len(samples)} samples at {sample_rate} Hz; "
            f"the chime window [{lead_in}, {chime_end}) lies outside the capture",
            "",
        )
    search = round(CHIME_TONE_SEARCH_SECONDS * sample_rate)
    window_start = max(0, lead_in - search)
    peak_energy = max(
        tone_energy_at(samples[at : at + window], sample_rate, CHIME_TONE_FREQUENCY_HZ)
        for at in range(window_start, min(lead_in + search, len(samples) - window) + 1, 48)
    )
    summary = (
        f"the audio energy at the collect chime's {CHIME_TONE_FREQUENCY_HZ:.0f} Hz tone "
        f"around the logged pickup frame {pickup_frame} is {peak_energy:.5f} against "
        f"the tone floor {CHIME_TONE_ENERGY_FLOOR:.5f}"
    )
    if peak_energy <= CHIME_TONE_ENERGY_FLOOR:
        return (
            f"the mixed audio at the logged pickup carries no collect chime: {summary}",
            "",
        )
    return (None, summary)


def chime_capture_reason(
    wav_path: Path,
    pickup_frame: int,
    frames_presented: int | None = None,
) -> tuple[str | None, str]:
    if not wav_path.is_file():
        return (f"the device lane wrote no audio capture at '{wav_path}'", "")
    try:
        sample_rate, samples = read_wav_mono(wav_path)
    except (OSError, ValueError, wave.Error) as error:
        return (f"the device audio capture '{wav_path}' is unreadable: {error}", "")
    if sample_rate <= 0 or not samples:
        return (f"the device audio capture '{wav_path}' carries no samples", "")
    return chime_window_finding(samples, sample_rate, pickup_frame, frames_presented)


def start_control_process() -> subprocess.Popen[str]:
    return subprocess.Popen(
        [str(player_binary()), str(DEVICE_BUNDLE_DIR), "--control-stdio"],
        cwd=REPO_ROOT,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )


def pump_control_responses(
    process: subprocess.Popen[str],
    responses: queue.Queue[str | None],
) -> None:
    if process.stdout is not None:
        for line in process.stdout:
            responses.put(line)
    responses.put(None)


def pump_control_errors(process: subprocess.Popen[str], errors: list[str]) -> None:
    if process.stderr is not None:
        errors.extend(process.stderr)


def stop_control_process(process: subprocess.Popen[str]) -> None:
    if process.stdin is not None:
        with contextlib.suppress(OSError):
            process.stdin.close()
    if process.poll() is None:
        try:
            process.wait(timeout=CONTROL_STDIO_STOP_TIMEOUT_SECONDS)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def control_request(
    process: subprocess.Popen[str],
    responses: queue.Queue[str | None],
    deadline: float,
    command: dict[str, object],
) -> dict[str, object]:
    if process.stdin is None:
        message = "control-stdio stdin is closed"
        raise ControlCheckError(message)
    remaining = deadline - time.monotonic()
    if remaining <= 0:
        message = "the control-stdio check exceeded its time budget"
        raise ControlCheckError(message)
    try:
        process.stdin.write(json.dumps(command) + "\n")
        process.stdin.flush()
        line = responses.get(timeout=remaining)
    except OSError as error:
        message = f"control-stdio write failed: {error}"
        raise ControlCheckError(message) from error
    except queue.Empty as error:
        message = "control-stdio timed out without a response"
        raise ControlCheckError(message) from error
    if line is None:
        message = "control-stdio closed the connection without a response"
        raise ControlCheckError(message)
    try:
        payload = json.loads(line)
    except ValueError as error:
        message = f"control-stdio returned invalid JSON: {error}"
        raise ControlCheckError(message) from error
    if not isinstance(payload, dict):
        message = "control-stdio returned a non-object response"
        raise ControlCheckError(message)
    if payload.get("ok") is not True:
        detail = payload.get("error", "unknown error")
        message = f"control-stdio command {command['cmd']} failed: {detail}"
        raise ControlCheckError(message)
    return payload


def control_state(payload: dict[str, object]) -> int:
    missing = [field for field in CONTROL_STATE_FIELDS if field not in payload]
    if missing:
        names = ", ".join(missing)
        message = f"control-stdio state response lacks contract C3 fields: {names}"
        raise ControlCheckError(message)
    frames = payload["frames"]
    if not isinstance(frames, int) or isinstance(frames, bool):
        message = "control-stdio state response frames is not an integer"
        raise ControlCheckError(message)
    script_host = payload["script_host"]
    if script_host != "coreclr":
        message = (
            "control-stdio state response did not host the game's scripts on CoreCLR "
            f"(script_host={script_host!r})"
        )
        raise ControlCheckError(message)
    return frames


def drive_control_session(
    process: subprocess.Popen[str],
    responses: queue.Queue[str | None],
    deadline: float,
    errors: list[str],
) -> int:
    control_request(process, responses, deadline, {"cmd": "play"})
    control_state(control_request(process, responses, deadline, {"cmd": "state"}))
    control_request(
        process,
        responses,
        deadline,
        {
            "cmd": "inject_input",
            "events": [
                {"kind": "key", "key": CONTROL_STDIO_KEY_W, "pressed": True},
                {"kind": "key", "key": CONTROL_STDIO_KEY_D, "pressed": True},
            ],
        },
    )
    frames = 0
    while frames < CONTROL_STDIO_MAX_FRAMES:
        control_request(
            process,
            responses,
            deadline,
            {"cmd": "step", "frames": CONTROL_STDIO_CHUNK_FRAMES},
        )
        frames += CONTROL_STDIO_CHUNK_FRAMES
        if game_progress_reason(errors) is None:
            return game_score(errors) or 0
    message = (
        f"drove the ball forward for {frames} frames but the player logged no collected pickup"
    )
    raise ControlCheckError(message)


def control_stdio_check(budget_seconds: float) -> str | None:
    deadline = time.monotonic() + min(budget_seconds, CONTROL_STDIO_BUDGET_SECONDS)
    responses: queue.Queue[str | None] = queue.Queue()
    errors: list[str] = []
    process = start_control_process()
    threading.Thread(
        target=pump_control_responses,
        args=(process, responses),
        daemon=True,
    ).start()
    threading.Thread(
        target=pump_control_errors,
        args=(process, errors),
        daemon=True,
    ).start()
    try:
        drive_control_session(process, responses, deadline, errors)
    except ControlCheckError as error:
        return str(error)
    except OSError as error:
        return f"control-stdio process failed: {error}"
    finally:
        stop_control_process(process)
    return None


class ControlCheckError(Exception):
    pass


def prepare_package_device_tests(package: str) -> int:
    label = f"{package.removeprefix('unitas-')}-device-prepare"
    rc, _ = run_step(
        label,
        (
            "cargo",
            "test",
            "-p",
            package,
            "--features",
            "device",
            "--",
            "--list",
        ),
        BUILD_BUDGET_SECONDS,
    )
    return rc


def run_package_device_gates(budget_seconds: float) -> int:
    for package in DEVICE_PACKAGES:
        rc = prepare_package_device_tests(package)
        if rc != 0:
            return rc
        label = f"{package.removeprefix('unitas-')}-device"
        rc, _ = run_step(
            label,
            ("cargo", "test", "-p", package, "--features", "device"),
            budget_seconds,
        )
        if rc != 0:
            return rc
    for package in DEVICE_PACKAGES:
        label = f"{package.removeprefix('unitas-')}-clippy"
        rc, _ = run_step(
            label,
            (
                "cargo",
                "clippy",
                "-p",
                package,
                "--features",
                "device",
                "--all-targets",
                "--",
                "-D",
                "clippy::correctness",
                "-D",
                "clippy::suspicious",
            ),
            budget_seconds,
        )
        if rc != 0:
            return rc
    return 0


def stage_device_bundle(budget_seconds: float) -> int:
    rc, _ = run_step(
        "stage-bundle",
        (
            str(player_binary()),
            "--project",
            str(DEVICE_PROJECT),
            "--stage",
            str(DEVICE_BUNDLE_DIR),
        ),
        budget_seconds,
    )
    return rc


def prepare_actual_capture(actual_capture: Path | None, budget_seconds: float) -> tuple[int, Path]:
    if actual_capture is not None:
        return 0, actual_capture
    rc, _ = run_step(
        "capture-gpu-frame",
        (
            str(player_binary()),
            str(DEVICE_BUNDLE_DIR),
            "--capture-reference",
            str(ACTUAL_CAPTURE_PATH),
        ),
        budget_seconds,
    )
    return rc, ACTUAL_CAPTURE_PATH


def audio_underflow_measurement(
    report: dict[str, str] | None,
) -> tuple[int | None, str | None]:
    frames = int(report["audio_underflow_frames"]) if report is not None else None
    if frames is None:
        return None, ("the device verification line carries no audio_underflow_frames measurement")
    if frames:
        return frames, (
            f"device audio callbacks synthesized {frames} silent frames (producer starvation)"
        )
    return frames, None


def device_lane_failure(
    report: dict[str, str] | None,
    output: str,
    fps_reason: str | None,
    budget_seconds: float,
) -> tuple[str, str | None, str, list[dict[str, object]]]:
    lines = output.splitlines()
    checks: list[dict[str, object]] = []
    contract_reason = device_failure_reason(report)
    progress_reason = game_progress_reason(lines)
    frames = device_frames(report)
    contract_detail = contract_reason or ""
    if not contract_detail and frames is not None:
        contract_detail = f"the window presented {frames} frames"
    checks.append(
        check_line(
            "device-contract",
            ok=contract_reason is None,
            value=frames,
            detail=contract_detail,
        )
    )
    score = game_score(lines)
    progress_detail = progress_reason or ""
    if not progress_detail and score is not None:
        progress_detail = f"the sample game reports a score of {score}"
    checks.append(
        check_line(
            "game-progress",
            ok=progress_reason is None,
            value=score,
            threshold=1,
            detail=progress_detail,
        )
    )
    reason = contract_reason or progress_reason
    stage = "device-verify"
    if reason is None:
        reason = fps_reason
    fps = parse_sustained_fps(output)
    fps_detail = fps_reason or ""
    if not fps_detail and fps is not None:
        fps_detail = (
            f"sustained {fps:.1f} FPS against the interactive floor {MIN_SUSTAINED_FPS:.1f}"
        )
    checks.append(
        check_line(
            "sustained-fps",
            ok=fps_reason is None,
            value=fps,
            threshold=MIN_SUSTAINED_FPS,
            detail=fps_detail,
        )
    )
    chime_reason: str | None = "the player's log output carries no collected pickup chime frame"
    chime_summary = ""
    chime_frames = pickup_frames(lines)
    if chime_frames:
        presented = device_frames(report) if report is not None else None
        chime_reason, chime_summary = chime_capture_reason(
            DEVICE_AUDIO_WAV,
            chime_frames[0],
            presented,
        )
    checks.append(
        check_line(
            "device-audio",
            ok=chime_reason is None,
            value=chime_summary or None,
            detail=chime_reason or "",
        )
    )
    underflow_frames, underflow_reason = audio_underflow_measurement(report)
    checks.append(
        check_line(
            "audio-underflow",
            ok=underflow_reason is None,
            value=underflow_frames,
            detail=underflow_reason or "",
        )
    )
    if reason is None:
        stage = "device-audio"
        reason = chime_reason
    if reason is None and underflow_reason is not None:
        stage = "audio-underflow"
        reason = underflow_reason
    if reason is None:
        control_reason = control_stdio_check(budget_seconds)
        checks.append(
            check_line("control-stdio", ok=control_reason is None, detail=control_reason or "")
        )
        stage = "control-stdio"
        reason = control_reason
    return stage, reason, chime_summary, checks


def device_frames(report: dict[str, str] | None) -> int | None:
    if report is None:
        return None
    frames = report.get("frames_presented")
    if frames is None:
        return None
    return int(frames)


def web_target_installed(rustup: str) -> bool:
    try:
        installed = subprocess.run(
            (rustup, "target", "list", "--installed"),
            cwd=REPO_ROOT,
            check=False,
            capture_output=True,
            text=True,
            errors="replace",
            timeout=TARGET_LIST_TIMEOUT_SECONDS,
        )
    except (OSError, subprocess.TimeoutExpired):
        return False
    return installed.returncode == 0 and WEB_TARGET in installed.stdout.split()


def ensure_web_target() -> int:
    rustup = shutil.which("rustup")
    if rustup is None:
        return 0
    if web_target_installed(rustup):
        return 0
    rc, _ = run_step(
        "web-target-install",
        (rustup, "target", "add", WEB_TARGET),
        BUILD_BUDGET_SECONDS,
    )
    return rc


def stage_device_player_binary() -> None:
    staged = LANE_DIR / "unitas-player"
    staged.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(PLAYER_BINARY, staged)


def player_binary() -> Path:
    staged = LANE_DIR / "unitas-player"
    return staged if staged.is_file() else PLAYER_BINARY


def run_build_gates() -> int:
    rc, _ = run_step(
        "build-player",
        (
            "cargo",
            "build",
            "-p",
            "unitas-build",
            "--bin",
            "unitas-player",
            "--features",
            "device",
        ),
        BUILD_BUDGET_SECONDS,
    )
    if rc != 0:
        return rc
    rc, _ = run_step(
        "build-runtime-library",
        (
            "cargo",
            "build",
            "-p",
            "unitas-runtime",
            "--features",
            "device",
        ),
        BUILD_BUDGET_SECONDS,
    )
    if rc != 0:
        return rc
    stage_device_player_binary()
    rc = ensure_web_target()
    if rc != 0:
        return rc
    rc, _ = run_step(
        "web-target",
        ("cargo", "check", "-p", WEB_CHECK_PACKAGE, "--target", WEB_TARGET),
        BUILD_BUDGET_SECONDS,
    )
    if rc != 0:
        return rc
    rc, _ = run_step(
        "web-runtime-target",
        ("cargo", "check", "-p", WEB_RUNTIME_PACKAGE, "--target", WEB_TARGET),
        BUILD_BUDGET_SECONDS,
    )
    if rc != 0:
        return rc
    sys.stdout.write(
        f"OK verify-device web-target: the renderer and runtime compile for {WEB_TARGET}\n"
    )
    return 0


def capture_and_compare_frame(
    checks: list[dict[str, object]],
    actual_capture: Path | None,
    budget_seconds: float,
) -> tuple[int, str] | None:
    rc, actual = prepare_actual_capture(actual_capture, budget_seconds)
    checks.append(
        check_line(
            "capture-gpu-frame",
            ok=rc == 0,
            detail="" if rc == 0 else f"the GPU frame capture exited {rc}",
        )
    )
    if rc != 0:
        return (rc, f"the GPU frame capture exited {rc}")
    ok, mean, _max, summary = compare_bmp_files(
        actual,
        DEFAULT_REFERENCE_BMP,
        DEFAULT_TOLERANCE,
    )
    checks.append(
        check_line(
            "reference-compare",
            ok=ok,
            value=mean,
            threshold=DEFAULT_TOLERANCE,
            detail=summary,
        )
    )
    if not ok:
        sys.stderr.write(f"FAIL verify-device (reference-compare): {summary} ({POLICY_CITATION})\n")
        return (1, summary)
    sys.stdout.write(f"OK verify-device reference-compare: {summary}\n")
    return None


def run_device_checks(
    budget_seconds: float,
    checks: list[dict[str, object]],
) -> int:
    rc, output = run_step(
        "device-verify",
        (
            str(player_binary()),
            str(DEVICE_BUNDLE_DIR),
            "--verify-device",
            str(DEFAULT_REFERENCE_BMP),
            "--frames",
            str(DEVICE_FRAMES),
        ),
        budget_seconds,
    )
    checks.append(
        check_line(
            "device-verify",
            ok=rc == 0,
            detail="" if rc == 0 else f"the device verification step exited {rc}",
        )
    )
    if rc != 0:
        write_report(build_report(checks, f"the device verification step exited {rc}", ok=False))
        return rc
    report = parse_device_report(output)
    sustained_fps_text, fps_reason = sustained_fps_measurement(output)
    stage, reason, chime_summary, stage_checks = device_lane_failure(
        report, output, fps_reason, budget_seconds
    )
    checks.extend(stage_checks)
    if reason is not None:
        sys.stderr.write(f"FAIL verify-device ({stage}): {reason} ({POLICY_CITATION})\n")
        write_report(build_report(checks, reason, ok=False))
        return 1
    canvas_summary = ""
    if report is not None:
        canvas_summary = (
            f" Canvas text: {'; '.join(canvas_texts(report))}, "
            f"canvas on screen={report['canvas']}, shadows on screen={report['shadow']}."
        )
    sys.stdout.write(
        "OK verify-device device-verify: the window presented frames, the GPU frame matched "
        "the approved reference within tolerance, the default audio device played the mixed audio, "
        "the uGUI canvas and the project shadows were part of the presented frame, "
        "and the synthetic input events moved the sample scene. Sustained frame rate: "
        f"{sustained_fps_text} FPS (interactive floor {MIN_SUSTAINED_FPS:.1f}){canvas_summary}\n"
        "OK verify-device control-stdio: the packaged player hosted the game's scripts on "
        "CoreCLR and the scripted input drove the ball into a pickup\n"
        f"OK verify-device device-audio: the captured device stream carries the collect "
        f"chime: {chime_summary}\n"
    )

    rc = run_package_device_gates(budget_seconds)
    checks.append(
        check_line(
            "package-device-gates",
            ok=rc == 0,
            detail="" if rc == 0 else f"the device package gates exited {rc}",
        )
    )
    if rc == 0:
        sys.stdout.write("OK verify-device\n")
    write_report(build_report(checks, "", ok=rc == 0))
    return rc


def run_device_lane(
    actual_capture: Path | None = None,
    budget_seconds: float = DEFAULT_BUDGET_SECONDS,
) -> int:
    sys.stdout.write(metadata_text() + "\n")
    checks: list[dict[str, object]] = []
    rc = run_build_gates()
    checks.append(
        check_line(
            "build-gates",
            ok=rc == 0,
            detail="" if rc == 0 else f"the build gates exited {rc}",
        )
    )
    if rc != 0:
        write_report(build_report(checks, f"the build gates exited {rc}", ok=False))
        return rc

    rc = stage_device_bundle(budget_seconds)
    checks.append(
        check_line(
            "stage-bundle",
            ok=rc == 0,
            detail="" if rc == 0 else f"the bundle staging step exited {rc}",
        )
    )
    if rc != 0:
        write_report(build_report(checks, f"the bundle staging step exited {rc}", ok=False))
        return rc

    failure = capture_and_compare_frame(checks, actual_capture, budget_seconds)
    if failure is not None:
        rc, reason = failure
        write_report(build_report(checks, reason, ok=False))
        return rc

    return run_device_checks(budget_seconds, checks)


def run_compare_command(args: Sequence[str]) -> int:
    if len(args) not in (COMPARE_ARG_COUNT, COMPARE_WITH_TOLERANCE_ARG_COUNT):
        sys.stderr.write(help_text() + "\n")
        return 2
    actual = Path(args[1])
    reference = Path(args[2])
    tolerance = DEFAULT_TOLERANCE
    if len(args) == COMPARE_WITH_TOLERANCE_ARG_COUNT:
        if args[3] != "--tolerance":
            sys.stderr.write(help_text() + "\n")
            return 2
        try:
            tolerance = float(args[4])
        except ValueError:
            sys.stderr.write(f"invalid tolerance: {args[4]}\n")
            return 2
    ok, _mean, _max, summary = compare_bmp_files(actual, reference, tolerance)
    if not ok:
        sys.stderr.write(f"FAIL verify-device (compare): {summary} ({POLICY_CITATION})\n")
        return 1
    sys.stdout.write(f"OK verify-device (compare): {summary}\n")
    return 0


def main(argv: Sequence[str]) -> int:
    args = list(argv[1:])
    if not args:
        return run_device_lane()
    if args in (["--help"], ["-h"]):
        sys.stdout.write(help_text() + "\n")
        return 0
    if args == ["--metadata"]:
        sys.stdout.write(metadata_text() + "\n")
        return 0
    if args[0] == "--actual" and len(args) == ACTUAL_ARG_COUNT:
        return run_device_lane(actual_capture=Path(args[1]))
    if args[0] == "--compare":
        return run_compare_command(args)
    sys.stderr.write(help_text() + "\n")
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
