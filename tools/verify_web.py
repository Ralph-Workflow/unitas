from __future__ import annotations

import http.client
import http.server
import itertools
import json
import os
import shutil
import struct
import sys
import threading
import time
import zlib
from collections import Counter
from pathlib import Path
from typing import TYPE_CHECKING, ClassVar, NamedTuple
from urllib.parse import parse_qs, urlparse

if TYPE_CHECKING:
    import socket
    import socketserver
    from collections.abc import Sequence

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from tools.verify_timed import (
    BOUNDED_STEP_TIMEOUT_EXIT_CODE,
    StepOptions,
    run_bounded_step,
)
from tools.wasm_opt_filter import REAL_WASM_OPT_ENV, prepare_binaryen_compat

REPO_ROOT = Path(__file__).resolve().parent.parent
LANE_DIR = REPO_ROOT / "target" / "web-lane"
APP_DIR = LANE_DIR / "app"
SELF_CHECK_DIR = LANE_DIR / "self-check"
REPORT_PATH = LANE_DIR / "report.json"
CONSOLE_LOG_PATH = LANE_DIR / "console.log"
SCREENSHOT_PATH = LANE_DIR / "screenshot.png"
DRIVER_PATH = REPO_ROOT / "tools" / "web_lane_driver.mjs"
PLAYER_BINARY = REPO_ROOT / "target" / "debug" / "unitas-player"
WEB_MODULE_PACKAGE = "unitas-web-module"
BUILD_PACKAGE = "unitas-build"
WEB_TARGET = "wasm32-unknown-emscripten"
EMSDK_PACKS = Path.home() / ".dotnet" / "packs"
EMSDK_SDK_PACK = "Microsoft.NET.Runtime.Emscripten.3.1.34.Sdk.osx-arm64/8.0.34"
EMSDK_NODE_PACK = "Microsoft.NET.Runtime.Emscripten.3.1.34.Node.osx-arm64/8.0.34"
EMSDK_PYTHON_PACK = "Microsoft.NET.Runtime.Emscripten.3.1.34.Python.osx-arm64/8.0.34"
EMSDK_TOOLS = EMSDK_PACKS / EMSDK_SDK_PACK / "tools"
EMSDK_NODE_TOOLS = EMSDK_PACKS / EMSDK_NODE_PACK / "tools" / "bin"
EMSDK_PYTHON_TOOLS = EMSDK_PACKS / EMSDK_PYTHON_PACK / "tools" / "bin"
EMSDK_PATH = ":".join(
    [
        str(EMSDK_TOOLS / "emscripten"),
        str(EMSDK_TOOLS / "bin"),
        str(EMSDK_NODE_TOOLS),
        str(EMSDK_PYTHON_TOOLS),
    ]
)
BINARYEN_REAL_BIN = EMSDK_TOOLS / "bin-inner" / "bin"
BINARYEN_COMPAT_ROOT = LANE_DIR / "binaryen-compat"
WASM_OPT_FILTER = REPO_ROOT / "tools" / "wasm_opt_filter.py"
EMSCRIPTEN_ENV = {
    **os.environ,
    "PATH": EMSDK_PATH + ":" + os.environ.get("PATH", ""),
    "EM_CACHE": str(Path.home() / ".emscripten-cache-unitas"),
    "EMSDK_NODE": str(EMSDK_NODE_TOOLS / "node"),
    "EM_CONFIG": str(REPO_ROOT / "tools" / "unitas_emscripten_config.py"),
    "PYTHON": str(EMSDK_PYTHON_TOOLS / "python3"),
    "EMSDK_PYTHON": str(EMSDK_PYTHON_TOOLS / "python3"),
    "CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_LINKER": "emcc",
    "RUSTFLAGS": "-C panic=abort -C link-arg=--no-entry "
    "-C link-arg=-sERROR_ON_UNDEFINED_SYMBOLS=0 -C link-arg=-sWASM_BIGINT",
}
PLAYER_PACKAGE_FLAG = "--package-web"
SCENE_FLAG = "--package-web-scene"
MARBLE_RUSH_SCENE = REPO_ROOT / "samples" / "marble-rush" / "Assets" / "Scenes" / "MarbleRush.unity"
UCSN_SUFFIX = ".ucsn"
UAUD_SUFFIX = ".uaud"
RAW_SCENE_SUFFIX = ".unity"
WEB_SCENE_URL_NAME = "scene.url"
REQUEST_LOG_SEPARATOR = " -> "
REQUEST_LOG_METHOD_SEPARATOR = " "
WEB_INDEX_HTML = "index.html"
WEB_LOADER_JS = "unitas-loader.js"
WEB_IDENTITY_FILE = "unity_identity.txt"
LANE_IDENTITY_PATH = "/__lane/prefs-identity"
IDENTITY_COMPANY_KEY = "company"
IDENTITY_PRODUCT_KEY = "product"
PREFS_FAILURE_PERMISSION_DENIED = 2
FRAMEWORK_DIR = "_framework"
DOTNET_NATIVE_WASM = "dotnet.native.wasm"
WEB_HOST_PROJECT = "bridge/Unitas.PlayerHost.Web"
SERVER_HOST = "127.0.0.1"
HTTP_TIMEOUT_SECONDS = 10
MIN_FRAMES = 60
FRAME_DEADLINE_SECONDS = 30
AUDIO_ENERGY_FLOOR = 0.0001
AUDIO_MAX_SILENT_RUN_MS = 750.0
AUDIO_MIN_TICKS = 8
AUDIO_MIN_SOUNDING_FRACTION = 0.75
AUDIO_EDGE_SILENCE_TICKS = 1
AUDIO_TONE_FREQUENCY_HZ = 55.0
AUDIO_WRONG_TONE_FREQUENCY_HZ = 875.0
AUDIO_TONE_ENERGY_FLOOR = 0.00005
AUDIO_TONE_RATIO_MIN = 1.25
DEFAULT_BUDGET_SECONDS = 180.0
BUILD_BUDGET_SECONDS = 900.0
PUBLISH_BUDGET_SECONDS = 600.0
DRIVER_BUDGET_SECONDS = 90.0
MODULE_BYTES_CEILING = 15728640
COLD_FIRST_FRAME_CEILING_MS = 3000
BAD_CLI_EXIT_CODE = 2
VERDICT_ARG_COUNT = 2
MIN_NON_DOMINANT_FRACTION = 0.005
MIN_CANVAS_EDGE = 64
INPUT_MODE_TRUSTED = "cdp-trusted"
INPUT_MODE_UNTRUSTED = "synthetic-untrusted"
INPUT_MODE_NONE = "none"
MOUSE_BUTTON_NAMES: tuple[str, ...] = ("left", "middle", "right")
MOUSE_STATE_UNOBSERVED = -1
KEY_STATE_UNOBSERVED = -1
KEY_STATE_UP = 0
KEY_STATE_DOWN = 1
NO_CANVAS_ANALYSIS = "no canvas screenshot was analyzed"
NO_CANVAS_REGION = (
    "the page exposed no canvas rect; the pixel oracle never falls back to a full-page screenshot"
)
CANVAS_REGION_TOLERANCE = 2
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
PNG_HEADER_FORMAT = ">IIBBBBB"
PNG_HEADER_LENGTH = struct.calcsize(PNG_HEADER_FORMAT)
PNG_CHUNK_PREFIX_LENGTH = 8
PNG_CHUNK_CHECKSUM_LENGTH = 4
PNG_BIT_DEPTH = 8
PNG_CHANNELS_BY_COLOR_TYPE: dict[int, int] = {0: 1, 2: 3, 4: 2, 6: 4}
PNG_FILTER_NONE = 0
PNG_FILTER_SUB = 1
PNG_FILTER_UP = 2
PNG_FILTER_AVERAGE = 3
PNG_FILTER_PAETH = 4
BYTE_MASK = 0xFF
POLICY_CITATION = "docs/ralph-workflow-policy/verification-policy.md § Gate lanes"
GATE_SCRIPT_CITATION = "docs/ralph-workflow-policy/gate-script-policy.md § Failure output"

MIME_TYPES: dict[str, str] = {
    ".html": "text/html; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".mjs": "text/javascript; charset=utf-8",
    ".wasm": "application/wasm",
    ".json": "application/json",
    ".css": "text/css; charset=utf-8",
    ".png": "image/png",
    ".svg": "image/svg+xml",
    ".txt": "text/plain; charset=utf-8",
    ".dll": "application/octet-stream",
    ".dat": "application/octet-stream",
    ".br": "application/octet-stream",
    ".gz": "application/octet-stream",
}
DEFAULT_CONTENT_TYPE = "application/octet-stream"

REPORT_FIELDS: tuple[str, ...] = (
    "lane",
    "ok",
    "url",
    "chrome",
    "frame_count",
    "min_frames",
    "first_frame_count",
    "elapsed_seconds",
    "frames_per_second",
    "booted",
    "error",
    "console_error_count",
    "console_errors",
    "console",
    "exception_count",
    "exceptions",
    "requests",
    "screenshot",
    "console_log",
    "duration_seconds",
    "publish_seconds",
    "module_bytes",
    "module_bytes_ceiling",
    "boot_milliseconds",
    "cold_first_frame_ceiling_ms",
    "canvas_rect",
    "canvas_width",
    "canvas_height",
    "canvas_pixel_count",
    "canvas_non_dominant_fraction",
    "canvas_analysis_error",
    "real_input_observed",
    "real_input_mode",
    "key_state_before",
    "key_state_down",
    "key_state_up",
    "present_status",
    "pointer_observed",
    "pointer_mode",
    "pointer_x",
    "pointer_y",
    "bodyMotionFramesBefore",
    "bodyMotionFramesAfter",
    "dashMarkerSeen",
    "gamepad_connected",
    "gamepad_button_observed",
    "gamepad_axis_observed",
    "device_probe_ran",
    "app_focus_before",
    "app_focus_blurred",
    "app_focus_after",
    "focus_delivered_count",
    "focus_delivered_count_before",
    "pause_delivered_count",
    "pause_delivered_count_before",
    "native_profiler_ms_first",
    "native_profiler_ms_second",
    "mouse_buttons",
    "mouse_button_summary",
    "prefs_persistence",
    "prefs_isolation",
    "prefs_storage_failure",
    "blocked_storage_console_error_count",
    "served_headers",
    "reason",
)

SCENE_FACTS_PREFIX = "unitas-scene-facts "
SCRIPT_INITIALIZED_COUNT_KEY = "scriptInitializedCount"
SCRIPT_SCENE_BOUND_COUNT_KEY = "scriptSceneBoundCount"
SCRIPT_LIFECYCLE_FAULT_COUNT_KEY = "scriptLifecycleFaultCount"
SCRIPT_LIFECYCLE_FAILURE_REASON_KEY = "scriptLifecycleFailureReason"
SCRIPT_LOAD_FAILURE_REASON_KEY = "scriptLoadFailureReason"
SCRIPT_UPDATE_COUNT_KEY = "scriptUpdateCount"
BODY_MOTION_FRAMES_BEFORE_KEY = "bodyMotionFramesBefore"
BODY_MOTION_FRAMES_AFTER_KEY = "bodyMotionFramesAfter"
DASH_MARKER_SEEN_KEY = "dashMarkerSeen"

LANE_METADATA: tuple[tuple[str, str], ...] = (
    ("owner", "platforms"),
    (
        "trigger",
        "changes to the web bootstrap, web packaging, or the wasm runtime surface",
    ),
    ("lane", "make verify-web"),
    (
        "evidence",
        "the lane report at target/web-lane/report.json, the captured browser console log "
        "and screenshot, and the lane exit status",
    ),
    ("review", "when the web player gains managed scripting or rendering"),
)

SELF_CHECK_HTML = """<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>unitas web lane self-check</title>
<style>body { margin: 0; }</style>
</head>
<body>
<canvas id="unitas-canvas" width="640" height="360"></canvas>
<div id="unitas-status">Running</div>
<script>
window.__unitas = {
  booted: true,
  frameCount: 0,
  error: null,
  keyState: 0,
  presentStatus: 0,
  lastPointer: null,
};
const canvas = document.getElementById("unitas-canvas");
const context = canvas.getContext("2d");
const paint = (frame) => {
  context.fillStyle = "#102030";
  context.fillRect(0, 0, 640, 360);
  context.fillStyle = "#e0a030";
  context.fillRect(40, 40, 200, 120);
  context.fillStyle = "#30c0a0";
  context.fillRect(320, 180, 240, 140);
  context.fillStyle = "#f0f0f0";
  context.fillRect((frame * 7) % 620, 0, 20, 360);
};
paint(0);
window.addEventListener("keydown", (event) => {
  if (event.code === "Space") {
    window.__unitas.keyState = 1;
  }
});
window.addEventListener("keyup", (event) => {
  if (event.code === "Space") {
    window.__unitas.keyState = 0;
  }
});
canvas.addEventListener("pointermove", (event) => {
  const rect = canvas.getBoundingClientRect();
  window.__unitas.lastPointer = {
    x: event.clientX - rect.left,
    y: event.clientY - rect.top,
  };
});
let frames = 0;
setInterval(() => {
  frames += 1;
  window.__unitas.frameCount = frames;
  paint(frames);
}, 16);
</script>
</body>
</html>
"""


def help_text() -> str:
    metadata_lines = [f"  {key}: {value}" for key, value in LANE_METADATA]
    usage = (
        "usage: verify_web.py [--help] [--metadata] [--verdict <driver-verdict.json>]\n"
        "       verify_web.py --self-check"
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


def run_step(
    label: str,
    command: Sequence[str],
    budget_seconds: float,
    env: dict[str, str] | None = None,
) -> tuple[int, str]:
    started = time.monotonic()
    returncode, output = run_bounded_step(
        f"verify-web ({label})",
        command,
        budget_seconds,
        StepOptions(env=env),
    )
    if returncode == BOUNDED_STEP_TIMEOUT_EXIT_CODE:
        return (1, "")
    elapsed = time.monotonic() - started
    if output:
        sys.stdout.write(output if output.endswith("\n") else output + "\n")
    sys.stdout.write(f"web-step {label} took {elapsed:.2f}s (exit {returncode})\n")
    if returncode != 0:
        cmd_str = " ".join(command)
        sys.stderr.write(
            f"FAIL verify-web ({label}): command {cmd_str} exited "
            f"{returncode}; every declared lane must pass hard "
            f"when run ({POLICY_CITATION})\n"
        )
    return (returncode, output)


def content_type_for(path: Path) -> str:
    return MIME_TYPES.get(path.suffix.lower(), DEFAULT_CONTENT_TYPE)


def as_int(value: object, default: int) -> int:
    if isinstance(value, bool):
        return default
    if isinstance(value, int | float):
        return int(value)
    if isinstance(value, str):
        try:
            return int(value)
        except ValueError:
            return default
    return default


def as_float(value: object, default: float) -> float:
    if isinstance(value, bool):
        return default
    if isinstance(value, int | float):
        return float(value)
    if isinstance(value, str):
        try:
            return float(value)
        except ValueError:
            return default
    return default


class DecodedPng(NamedTuple):
    width: int
    height: int
    channels: int
    pixels: bytes


class CanvasStats(NamedTuple):
    width: int
    height: int
    pixel_count: int
    non_dominant_fraction: float


class PackagedAppFacts(NamedTuple):
    module_bytes: int
    publish_seconds: float


EMPTY_PACKAGED_APP = PackagedAppFacts(0, 0.0)


def png_chunks(data: bytes) -> tuple[bytes, bytes]:
    if not data.startswith(PNG_SIGNATURE):
        msg = "the screenshot is not a PNG"
        raise ValueError(msg)
    offset = len(PNG_SIGNATURE)
    header = b""
    compressed = bytearray()
    while offset + PNG_CHUNK_PREFIX_LENGTH <= len(data):
        (length,) = struct.unpack(">I", data[offset : offset + 4])
        kind = data[offset + 4 : offset + PNG_CHUNK_PREFIX_LENGTH]
        body_end = offset + PNG_CHUNK_PREFIX_LENGTH + length
        if body_end + PNG_CHUNK_CHECKSUM_LENGTH > len(data):
            break
        body = data[offset + PNG_CHUNK_PREFIX_LENGTH : body_end]
        if kind == b"IHDR":
            header = body
        elif kind == b"IDAT":
            compressed += body
        elif kind == b"IEND":
            return header, bytes(compressed)
        offset = body_end + PNG_CHUNK_CHECKSUM_LENGTH
    msg = "the PNG is truncated before its IEND chunk"
    raise ValueError(msg)


def unfilter_sub(row: bytearray, _previous: bytes, channels: int) -> None:
    for index in range(channels, len(row)):
        row[index] = (row[index] + row[index - channels]) & BYTE_MASK


def unfilter_up(row: bytearray, previous: bytes, _channels: int) -> None:
    for index, above in enumerate(previous):
        row[index] = (row[index] + above) & BYTE_MASK


def unfilter_average(row: bytearray, previous: bytes, channels: int) -> None:
    for index, above in enumerate(previous):
        left = row[index - channels] if index >= channels else 0
        row[index] = (row[index] + ((left + above) >> 1)) & BYTE_MASK


def paeth_predictor(left: int, above: int, upper_left: int) -> int:
    estimate = left + above - upper_left
    distance_left = abs(estimate - left)
    distance_above = abs(estimate - above)
    distance_upper_left = abs(estimate - upper_left)
    if distance_left <= distance_above and distance_left <= distance_upper_left:
        return left
    if distance_above <= distance_upper_left:
        return above
    return upper_left


def unfilter_paeth(row: bytearray, previous: bytes, channels: int) -> None:
    for index, above in enumerate(previous):
        left = row[index - channels] if index >= channels else 0
        upper_left = previous[index - channels] if index >= channels else 0
        row[index] = (row[index] + paeth_predictor(left, above, upper_left)) & BYTE_MASK


def unfilter_none(_row: bytearray, _previous: bytes, _channels: int) -> None:
    return


PNG_UNFILTERS = {
    PNG_FILTER_NONE: unfilter_none,
    PNG_FILTER_SUB: unfilter_sub,
    PNG_FILTER_UP: unfilter_up,
    PNG_FILTER_AVERAGE: unfilter_average,
    PNG_FILTER_PAETH: unfilter_paeth,
}


def unfilter_scanlines(raw: bytes, width: int, height: int, channels: int) -> bytes:
    stride = width * channels
    if len(raw) != height * (stride + 1):
        msg = "the PNG pixel data does not match its declared dimensions"
        raise ValueError(msg)
    previous = bytes(stride)
    pixels = bytearray()
    for row_index in range(height):
        start = row_index * (stride + 1)
        unfilter = PNG_UNFILTERS.get(raw[start])
        if unfilter is None:
            msg = f"the PNG uses the unknown scanline filter {raw[start]}"
            raise ValueError(msg)
        row = bytearray(raw[start + 1 : start + 1 + stride])
        unfilter(row, previous, channels)
        pixels += row
        previous = bytes(row)
    return bytes(pixels)


def decode_png(data: bytes) -> DecodedPng:
    header, compressed = png_chunks(data)
    if len(header) != PNG_HEADER_LENGTH:
        msg = "the PNG carries no IHDR chunk"
        raise ValueError(msg)
    width, height, bit_depth, color_type, _compression, _filter, interlace = struct.unpack(
        PNG_HEADER_FORMAT, header
    )
    channels = PNG_CHANNELS_BY_COLOR_TYPE.get(color_type)
    if channels is None or bit_depth != PNG_BIT_DEPTH or interlace != 0:
        msg = (
            f"the PNG is color type {color_type}, bit depth {bit_depth}, interlace "
            f"{interlace}; only non-interlaced 8-bit gray, RGB, and RGBA are decoded"
        )
        raise ValueError(msg)
    try:
        raw = zlib.decompress(compressed)
    except zlib.error as error:
        msg = f"the PNG pixel data is corrupt: {error}"
        raise ValueError(msg) from error
    return DecodedPng(width, height, channels, unfilter_scanlines(raw, width, height, channels))


def analyze_canvas_png(data: bytes) -> CanvasStats:
    decoded = decode_png(data)
    pixel_count = decoded.width * decoded.height
    if pixel_count == 0:
        return CanvasStats(decoded.width, decoded.height, 0, 0.0)
    planes = [decoded.pixels[channel :: decoded.channels] for channel in range(decoded.channels)]
    dominant = max(Counter(zip(*planes, strict=True)).values())
    return CanvasStats(
        decoded.width, decoded.height, pixel_count, (pixel_count - dominant) / pixel_count
    )


def canvas_fields(stats: CanvasStats | None, error: str) -> dict[str, object]:
    if stats is None:
        return {
            "canvas_width": 0,
            "canvas_height": 0,
            "canvas_pixel_count": 0,
            "canvas_non_dominant_fraction": 0.0,
            "canvas_analysis_error": error,
        }
    return {
        "canvas_width": stats.width,
        "canvas_height": stats.height,
        "canvas_pixel_count": stats.pixel_count,
        "canvas_non_dominant_fraction": stats.non_dominant_fraction,
        "canvas_analysis_error": error,
    }


def analyze_screenshot(path: Path) -> dict[str, object]:
    try:
        stats = analyze_canvas_png(path.read_bytes())
    except OSError as error:
        return canvas_fields(None, f"the canvas screenshot {path} is unreadable: {error}")
    except ValueError as error:
        return canvas_fields(None, f"the canvas screenshot {path} is not a usable PNG: {error}")
    return canvas_fields(stats, "")


def canvas_percent(report: dict[str, object]) -> float:
    return as_float(report.get("canvas_non_dominant_fraction"), 0.0) * 100


def pixel_failure_reason(report: dict[str, object]) -> str | None:
    error = str(report.get("canvas_analysis_error", NO_CANVAS_ANALYSIS))
    if error:
        return error
    width = as_int(report.get("canvas_width"), 0)
    height = as_int(report.get("canvas_height"), 0)
    if min(width, height) < MIN_CANVAS_EDGE:
        return (
            f"the canvas region is {width}x{height} pixels; each edge needs at least "
            f"{MIN_CANVAS_EDGE} for the pixel check to mean anything"
        )
    fraction = as_float(report.get("canvas_non_dominant_fraction"), 0.0)
    if fraction < MIN_NON_DOMINANT_FRACTION:
        return (
            f"the canvas is blank: {fraction * 100:.3f}% of its {width}x{height} pixels differ "
            f"from the dominant color; the non-dominant fraction must reach "
            f"{MIN_NON_DOMINANT_FRACTION * 100:.1f}%"
        )
    return None


def input_failure_reason(report: dict[str, object]) -> str | None:
    mode = report.get("real_input_mode")
    if mode == INPUT_MODE_NONE:
        return (
            "the driver dispatched no Space key input to the page, so keyState was never "
            "driven through Input.dispatchKeyEvent"
        )
    states = (
        as_int(report.get("key_state_before"), KEY_STATE_UNOBSERVED),
        as_int(report.get("key_state_down"), KEY_STATE_UNOBSERVED),
        as_int(report.get("key_state_up"), KEY_STATE_UNOBSERVED),
    )
    if states != (KEY_STATE_UP, KEY_STATE_DOWN, KEY_STATE_UP):
        return (
            f"the Space key did not flip keyState 0 -> 1 -> 0 (observed {states[0]} before, "
            f"{states[1]} after key down, {states[2]} after key up)"
        )
    if report.get("real_input_observed") is not True:
        return (
            f"only the {mode} fallback KeyboardEvent flipped keyState; the trusted "
            "Input.dispatchKeyEvent did not, so real input is unproven"
        )
    return None


def optional_number(value: object) -> float | None:
    if isinstance(value, bool) or not isinstance(value, int | float):
        return None
    return float(value)


def optional_bool(value: object) -> bool | None:
    return value if isinstance(value, bool) else None


def canvas_rect_field(value: object) -> dict[str, float] | None:
    if not isinstance(value, dict):
        return None
    rect: dict[str, float] = {}
    for key in ("x", "y", "width", "height"):
        number = optional_number(value.get(key))
        if number is None:
            return None
        rect[key] = number
    return rect


def present_status_field(value: object) -> int | None:
    number = optional_number(value)
    return None if number is None else int(number)


def pointer_mode_field(value: object) -> str:
    if value in (INPUT_MODE_TRUSTED, INPUT_MODE_UNTRUSTED):
        return str(value)
    return INPUT_MODE_NONE


def audio_fields(value: object) -> dict[str, object]:
    if not isinstance(value, dict):
        value = {}
    ticks = value.get("ticks")
    errors = value.get("errors")
    return {
        "present": value.get("present") is True,
        "oracle_installed": value.get("oracle_installed") is True,
        "constructor_found": value.get("constructor_found") is True,
        "contexts": as_int(value.get("contexts"), 0),
        "sample_rate": as_int(value.get("sample_rate"), 0),
        "state": str(value.get("state", "none")),
        "errors": [str(entry) for entry in errors] if isinstance(errors, list) else [],
        "total_ticks": as_int(value.get("total_ticks"), 0),
        "ticks": [tick for tick in ticks if isinstance(tick, dict)]
        if isinstance(ticks, list)
        else [],
        "window_start_ms": as_float(value.get("window_start"), 0.0),
        "window_end_ms": as_float(value.get("window_end"), 0.0),
        "gesture": str(value.get("gesture", INPUT_MODE_NONE)),
        "gesture_note": str(value.get("gesture_note", "")),
    }


def clock_failure_reason(report: dict[str, object]) -> str | None:
    first = optional_number(report.get("native_profiler_ms_first"))
    second = optional_number(report.get("native_profiler_ms_second"))
    if first is None or second is None:
        return (
            "the page published no numeric nativeProfilerMs on both samples "
            f"(first {report.get('native_profiler_ms_first')}, "
            f"second {report.get('native_profiler_ms_second')})"
        )
    if second <= first or second <= 0.0:
        return (
            f"nativeProfilerMs did not advance between samples ({first} then {second}); "
            "the second sample must be larger than the first and positive"
        )
    return None


def input_fields(verdict: dict[str, object]) -> dict[str, object]:
    mode = verdict.get("input_mode")
    if mode not in (INPUT_MODE_TRUSTED, INPUT_MODE_UNTRUSTED):
        mode = INPUT_MODE_NONE
    before = as_int(verdict.get("key_state_before"), KEY_STATE_UNOBSERVED)
    down = as_int(verdict.get("key_state_down"), KEY_STATE_UNOBSERVED)
    after = as_int(verdict.get("key_state_up"), KEY_STATE_UNOBSERVED)
    return {
        "real_input_observed": mode == INPUT_MODE_TRUSTED
        and (before, down, after) == (KEY_STATE_UP, KEY_STATE_DOWN, KEY_STATE_UP),
        "real_input_mode": mode,
        "key_state_before": before,
        "key_state_down": down,
        "key_state_up": after,
    }


def mouse_button_entries(value: object) -> list[dict[str, object]]:
    if not isinstance(value, list):
        return []
    return [
        {str(key): item for key, item in entry.items()}
        for entry in value
        if isinstance(entry, dict)
    ]


def mouse_button_summary(entries: list[dict[str, object]]) -> str:
    parts: list[str] = []
    for entry in entries:
        name = str(entry.get("button", ""))
        press = as_int(entry.get("press_state"), MOUSE_STATE_UNOBSERVED)
        release = as_int(entry.get("release_state"), MOUSE_STATE_UNOBSERVED)
        parts.append(f"{name} press={press} release={release}")
    return ", ".join(parts)


def prefs_fields(value: object) -> dict[str, object]:
    if not isinstance(value, dict):
        return {}
    return {str(key): item for key, item in value.items()}


def parse_identity(text: str) -> tuple[str, str]:
    company = ""
    product = ""
    for line in text.splitlines():
        key, _, value = line.partition("=")
        if key.strip() == IDENTITY_COMPANY_KEY:
            company = value.strip()
        elif key.strip() == IDENTITY_PRODUCT_KEY:
            product = value.strip()
    return (company, product)


def identity_payload(company: str, product: str) -> bytes:
    text = f"company={company}\nproduct={product}\n"
    return text.encode("utf-8")


def find_web_root(app_dir: Path) -> Path | None:
    if (app_dir / WEB_INDEX_HTML).is_file():
        return app_dir
    candidates = sorted(app_dir.glob(f"*/{WEB_INDEX_HTML}"))
    if candidates:
        return candidates[0].parent
    return None


def web_root_failure_reason(root: Path) -> str | None:
    if (root / WEB_LOADER_JS).is_file():
        return (
            f"the packaged web app at {root} still carries {WEB_LOADER_JS}; the raw "
            f"loader path is deleted, so the packaging must stage the managed host"
        )
    framework = root / FRAMEWORK_DIR
    if not framework.is_dir():
        return (
            f"the packaged web app at {root} carries no {FRAMEWORK_DIR} directory next "
            f"to {WEB_INDEX_HTML}; the packaging must stage the published managed host"
        )
    if not (framework / DOTNET_NATIVE_WASM).is_file():
        return (
            f"the packaged web app at {root} carries no {FRAMEWORK_DIR}/{DOTNET_NATIVE_WASM}; "
            f"the engine's native module is missing from the managed payload"
        )
    return None


def packaged_module_bytes(root: Path) -> int:
    return sum(path.stat().st_size for path in root.rglob("*.wasm"))


def packaged_asset(root: Path, suffix: str) -> str:
    candidates = sorted(path for path in root.rglob(f"*{suffix}") if path.is_file())
    if not candidates:
        return ""
    return candidates[0].relative_to(root).as_posix()


def combine_header_values(headers: Sequence[tuple[str, str]]) -> dict[str, str]:
    combined: dict[str, str] = {}
    for name, value in headers:
        key = name.lower()
        existing = combined.get(key)
        combined[key] = value if existing is None else f"{existing}, {value}"
    return combined


def served_response_headers(port: int, path: str) -> dict[str, str]:
    connection = http.client.HTTPConnection(SERVER_HOST, port, timeout=HTTP_TIMEOUT_SECONDS)
    try:
        connection.request("GET", path)
        response = connection.getresponse()
        headers = combine_header_values(response.getheaders())
        response.read()
    except (OSError, http.client.HTTPException):
        return {}
    finally:
        connection.close()
    return headers


def capture_served_headers(port: int, root: Path) -> dict[str, object]:
    index = served_response_headers(port, f"/{WEB_INDEX_HTML}")
    wasm_path = packaged_asset(root, ".wasm")
    js_path = packaged_asset(root, ".js")
    wasm = served_response_headers(port, f"/{wasm_path}") if wasm_path else {}
    js = served_response_headers(port, f"/{js_path}") if js_path else {}
    return {
        "index": {
            "cross_origin_opener_policy": index.get("cross-origin-opener-policy", ""),
            "cross_origin_embedder_policy": index.get("cross-origin-embedder-policy", ""),
        },
        "wasm": {
            "path": wasm_path,
            "content_type": wasm.get("content-type", ""),
        },
        "js": {
            "path": js_path,
            "cache_control": js.get("cache-control", ""),
        },
    }


def driver_command(
    url: str,
    screenshot: Path,
    console_log: Path,
    min_frames: int = MIN_FRAMES,
    timeout_seconds: int = FRAME_DEADLINE_SECONDS,
) -> tuple[str, ...]:
    return (
        "node",
        str(DRIVER_PATH),
        "--url",
        url,
        "--screenshot",
        str(screenshot),
        "--console-log",
        str(console_log),
        "--min-frames",
        str(min_frames),
        "--timeout-seconds",
        str(timeout_seconds),
    )


def parse_driver_verdict(output: str) -> dict[str, object] | None:
    for line in reversed(output.splitlines()):
        stripped = line.strip()
        if not stripped.startswith("{"):
            continue
        try:
            payload = json.loads(stripped)
        except ValueError:
            continue
        if isinstance(payload, dict):
            return payload
    return None


def build_report(
    verdict: dict[str, object],
    url: str,
    requests: Sequence[str],
    *,
    packaged: PackagedAppFacts = EMPTY_PACKAGED_APP,
    served_headers: dict[str, object] | None = None,
) -> dict[str, object]:
    console_errors = verdict.get("console_errors")
    exceptions = verdict.get("exceptions")
    console = verdict.get("console")
    mouse_buttons = mouse_button_entries(verdict.get("mouse_buttons"))
    return {
        "lane": "verify-web",
        "ok": verdict.get("ok") is True,
        "url": url,
        "chrome": str(verdict.get("chrome", "")),
        "frame_count": as_int(verdict.get("frame_count"), 0),
        "min_frames": as_int(verdict.get("min_frames"), MIN_FRAMES),
        "first_frame_count": verdict.get("first_frame_count"),
        "elapsed_seconds": as_float(verdict.get("elapsed_seconds"), 0.0),
        "frames_per_second": as_float(verdict.get("frames_per_second"), 0.0),
        "booted": verdict.get("booted") is True,
        "error": verdict.get("error"),
        "console_error_count": as_int(verdict.get("console_error_count"), 0),
        "console_errors": list(console_errors) if isinstance(console_errors, list) else [],
        "console": console_texts(console),
        "exception_count": as_int(verdict.get("exception_count"), 0),
        "exceptions": list(exceptions) if isinstance(exceptions, list) else [],
        "requests": list(requests),
        "screenshot": str(verdict.get("screenshot", "")),
        "console_log": str(verdict.get("console_log", "")),
        "duration_seconds": as_float(verdict.get("driver_duration_seconds"), 0.0),
        "publish_seconds": as_float(packaged.publish_seconds, 0.0),
        "module_bytes": as_int(packaged.module_bytes, 0),
        "module_bytes_ceiling": MODULE_BYTES_CEILING,
        "boot_milliseconds": as_float(verdict.get("first_frame_milliseconds"), 0.0),
        "cold_first_frame_ceiling_ms": COLD_FIRST_FRAME_CEILING_MS,
        **canvas_fields(None, NO_CANVAS_ANALYSIS),
        **input_fields(verdict),
        "canvas_rect": canvas_rect_field(verdict.get("canvas_rect")),
        "present_status": present_status_field(verdict.get("present_status")),
        "pointer_observed": verdict.get("pointer_observed") is True,
        "pointer_mode": pointer_mode_field(verdict.get("pointer_mode")),
        "pointer_x": optional_number(verdict.get("pointer_x")),
        "pointer_y": optional_number(verdict.get("pointer_y")),
        "bodyMotionFramesBefore": optional_number(verdict.get(BODY_MOTION_FRAMES_BEFORE_KEY)),
        "bodyMotionFramesAfter": optional_number(verdict.get(BODY_MOTION_FRAMES_AFTER_KEY)),
        "dashMarkerSeen": verdict.get(DASH_MARKER_SEEN_KEY) is True,
        "gamepad_connected": verdict.get("gamepad_connected") is True,
        "gamepad_button_observed": verdict.get("gamepad_button_observed") is True,
        "gamepad_axis_observed": verdict.get("gamepad_axis_observed") is True,
        "device_probe_ran": verdict.get("device_probe_ran") is True,
        "app_focus_before": optional_bool(verdict.get("app_focus_before")),
        "app_focus_blurred": optional_bool(verdict.get("app_focus_blurred")),
        "app_focus_after": optional_bool(verdict.get("app_focus_after")),
        "focus_delivered_count": as_int(verdict.get("focus_delivered_count"), 0),
        "focus_delivered_count_before": as_int(verdict.get("focus_delivered_count_before"), 0),
        "pause_delivered_count": as_int(verdict.get("pause_delivered_count"), 0),
        "pause_delivered_count_before": as_int(verdict.get("pause_delivered_count_before"), 0),
        "native_profiler_ms_first": optional_number(verdict.get("native_profiler_ms_first")),
        "native_profiler_ms_second": optional_number(verdict.get("native_profiler_ms_second")),
        "mouse_buttons": mouse_buttons,
        "mouse_button_summary": mouse_button_summary(mouse_buttons),
        "prefs_persistence": prefs_fields(verdict.get("prefs_persistence")),
        "prefs_isolation": prefs_fields(verdict.get("prefs_isolation")),
        "prefs_storage_failure": prefs_fields(verdict.get("prefs_storage_failure")),
        "blocked_storage_console_error_count": as_int(
            verdict.get("blocked_storage_console_error_count"), 0
        ),
        "served_headers": dict(served_headers) if served_headers is not None else {},
        "audio": audio_fields(verdict.get("audio")),
        "reason": str(verdict.get("reason", "")),
    }


def console_texts(console: object) -> list[str]:
    if not isinstance(console, list):
        return []
    texts: list[str] = []
    for entry in console:
        if isinstance(entry, dict):
            texts.append(str(entry.get("text", "")))
        elif isinstance(entry, str):
            texts.append(entry)
    return texts


def scene_facts(console: object) -> dict[str, object] | None:
    if not isinstance(console, list):
        return None
    for text in console:
        if not isinstance(text, str) or not text.startswith(SCENE_FACTS_PREFIX):
            continue
        try:
            payload = json.loads(text[len(SCENE_FACTS_PREFIX) :])
        except ValueError:
            continue
        if isinstance(payload, dict):
            return payload
    return None


def scene_failure_reason(report: dict[str, object]) -> str | None:
    facts = scene_facts(report.get("console"))
    if facts is None:
        return (
            "the packaged web player published no scene facts; the shell never loaded a "
            "scene through unitas_runtime_load_cooked_scene_bytes"
        )
    object_count = as_int(facts.get("sceneObjectCount"), 0)
    if object_count <= 0:
        return f"the loaded scene carries {object_count} objects; at least 1 is required"
    scene_ready = as_int(facts.get("sceneReady"), 0)
    if scene_ready != 1:
        return f"the runtime reports scene_ready={scene_ready}; the lane requires 1"
    frame_count = as_int(report.get("frame_count"), 0)
    if frame_count < as_int(report.get("min_frames"), MIN_FRAMES):
        return (
            f"the web player advanced {frame_count} frames after the scene load; "
            f"at least {as_int(report.get('min_frames'), MIN_FRAMES)} are required"
        )
    return None


def analyze_verdict_screenshot(verdict: dict[str, object]) -> dict[str, object]:
    screenshot = str(verdict.get("screenshot", ""))
    if not screenshot:
        return canvas_fields(None, "the driver captured no canvas screenshot")
    rect = canvas_rect_field(verdict.get("canvas_rect"))
    if rect is None:
        return canvas_fields(None, NO_CANVAS_REGION)
    fields = analyze_screenshot(Path(screenshot))
    if str(fields["canvas_analysis_error"]):
        return fields
    width = as_int(fields["canvas_width"], 0)
    height = as_int(fields["canvas_height"], 0)
    if (
        abs(width - rect["width"]) > CANVAS_REGION_TOLERANCE
        or abs(height - rect["height"]) > CANVAS_REGION_TOLERANCE
    ):
        return canvas_fields(
            None,
            f"the captured image is {width}x{height} pixels; the canvas region is "
            f"{rect['width']:g}x{rect['height']:g} pixels, so the capture is not the canvas",
        )
    return fields


def request_entries(requests: object) -> list[tuple[str, str]]:
    entries: list[tuple[str, str]] = []
    if not isinstance(requests, list):
        return entries
    for line in requests:
        if not isinstance(line, str):
            continue
        head, _, tail = line.partition(REQUEST_LOG_SEPARATOR)
        _, _, path = head.partition(REQUEST_LOG_METHOD_SEPARATOR)
        entries.append((path or head, tail.split(REQUEST_LOG_METHOD_SEPARATOR, 1)[0]))
    return entries


def cooked_failure_reason(report: dict[str, object]) -> str | None:
    entries = request_entries(report.get("requests"))
    for path, _code in entries:
        if path.endswith(RAW_SCENE_SUFFIX):
            return (
                f"the packaged player requested a raw .unity scene ({path}); the packaged "
                "app must fetch the cooked payload, never the raw scene"
            )
    cooked = [entry for entry in entries if entry[0].endswith(UCSN_SUFFIX)]
    if not cooked:
        return (
            "the browser never requested the cooked startup payload (*.ucsn); the "
            "bootstrap must fetch scene.url and then the cooked scene bytes"
        )
    for path, code in cooked:
        if code != "200":
            return (
                f"the cooked startup payload request for {path} returned {code}; "
                "the lane requires 200"
            )
    return None


def cooked_request_path(report: dict[str, object]) -> str:
    for path, _code in request_entries(report.get("requests")):
        if path.endswith(UCSN_SUFFIX):
            return path
    return ""


def script_failure_reason(facts: dict[str, object]) -> str | None:
    if SCRIPT_INITIALIZED_COUNT_KEY not in facts or SCRIPT_SCENE_BOUND_COUNT_KEY not in facts:
        if SCRIPT_INITIALIZED_COUNT_KEY not in facts:
            missing_reason = (
                f"the unitas-scene-facts console line carries no {SCRIPT_INITIALIZED_COUNT_KEY}; "
                "the lane requires the number of packaged game scripts whose lifecycle "
                "callback ran in the browser"
            )
        else:
            missing_reason = (
                f"the unitas-scene-facts console line carries no {SCRIPT_SCENE_BOUND_COUNT_KEY}; "
                "the lane requires the number of packaged game scripts the scene bound to a "
                "native scene entity"
            )
        return missing_reason
    load_failure = str(facts.get(SCRIPT_LOAD_FAILURE_REASON_KEY, ""))
    if load_failure:
        return (
            f"the unitas-scene-facts console line carries "
            f"{SCRIPT_LOAD_FAILURE_REASON_KEY}='{load_failure}'; the lane requires the "
            "browser host to load the packaged game scripts and initialize them"
        )
    script_count = as_int(facts.get(SCRIPT_INITIALIZED_COUNT_KEY), 0)
    if script_count <= 0:
        return (
            f"the unitas-scene-facts console line carries {SCRIPT_INITIALIZED_COUNT_KEY}="
            f"{script_count}; the lane requires at least 1 packaged game script whose "
            "lifecycle callback ran in the browser"
        )
    scene_bound = as_int(facts.get(SCRIPT_SCENE_BOUND_COUNT_KEY), 0)
    if scene_bound < script_count:
        return (
            f"the unitas-scene-facts console line carries {SCRIPT_SCENE_BOUND_COUNT_KEY}="
            f"{scene_bound} below {SCRIPT_INITIALIZED_COUNT_KEY}={script_count}; the lane "
            "requires every initialized packaged game script to be bound to a native "
            "scene entity"
        )
    return script_lifecycle_fault_reason(facts)


def script_lifecycle_fault_reason(facts: dict[str, object]) -> str | None:
    faults = as_int(facts.get(SCRIPT_LIFECYCLE_FAULT_COUNT_KEY), 0)
    if faults <= 0:
        return None
    reason = str(facts.get(SCRIPT_LIFECYCLE_FAILURE_REASON_KEY, ""))
    return (
        f"the unitas-scene-facts console line carries {SCRIPT_LIFECYCLE_FAULT_COUNT_KEY}="
        f"{faults} ('{reason}'); the lane requires the packaged game scripts' lifecycle "
        "callbacks to run without a fault"
    )


def script_update_failure_reason(report: dict[str, object]) -> str | None:
    facts = scene_facts(report.get("console"))
    if facts is None:
        return (
            "the packaged web player published no unitas-scene-facts console line; the "
            f"lane cannot see {SCRIPT_UPDATE_COUNT_KEY} without it"
        )
    if SCRIPT_UPDATE_COUNT_KEY not in facts:
        return (
            f"the unitas-scene-facts console line carries no {SCRIPT_UPDATE_COUNT_KEY}; "
            "the lane requires the packaged game scripts' Update callbacks to run in "
            "the browser"
        )
    updates = as_int(facts.get(SCRIPT_UPDATE_COUNT_KEY), 0)
    if updates <= 0:
        return (
            f"the unitas-scene-facts console line carries {SCRIPT_UPDATE_COUNT_KEY}="
            f"{updates}; the lane requires the packaged game scripts' Update callbacks "
            "to run in the browser"
        )
    return None


def input_gameplay_failure_reason(report: dict[str, object]) -> str | None:
    before = optional_number(report.get(BODY_MOTION_FRAMES_BEFORE_KEY))
    after = optional_number(report.get(BODY_MOTION_FRAMES_AFTER_KEY))
    if before is None or after is None:
        return (
            f"the driver observed no {BODY_MOTION_FRAMES_BEFORE_KEY}/"
            f"{BODY_MOTION_FRAMES_AFTER_KEY} on window.__unitas; the lane requires the "
            "packaged web host to publish the body motion frame counter"
        )
    if after <= before:
        return (
            f"{BODY_MOTION_FRAMES_BEFORE_KEY}={before} did not advance to "
            f"{BODY_MOTION_FRAMES_AFTER_KEY}={after} while the movement key was held; "
            "the lane requires the packaged game scripts to move the body from the held key"
        )
    if report.get(DASH_MARKER_SEEN_KEY) is not True:
        return (
            f"{DASH_MARKER_SEEN_KEY} was not true; the lane requires the packaged game "
            "scripts to log the dash marker after the trusted Space key"
        )
    return None


def gamepad_failure_reason(report: dict[str, object]) -> str | None:
    if report.get("device_probe_ran") is not True:
        return None
    if report.get("gamepad_connected") is not True:
        return (
            "the packaged web player published no connected gamepad; the lane requires "
            "the managed host to observe the browser gamepad as connected"
        )
    if report.get("gamepad_button_observed") is not True:
        return (
            "the packaged web player observed no gamepad button press; the lane requires "
            "the managed host to publish the pressed gamepad button index"
        )
    if report.get("gamepad_axis_observed") is not True:
        return (
            "the packaged web player observed no gamepad axis movement; the lane requires "
            "the managed host to publish the moved gamepad axis"
        )
    return None


def focus_blur_failure_reason(blurred: object) -> str | None:
    if blurred is None:
        return (
            "the managed host published no application_is_focused=False while the window "
            "was blurred; the lane requires the blur to clear the focus flag"
        )
    if blurred is not False:
        return (
            f"the managed host reported application_is_focused={blurred!r} while the window "
            "was blurred; the lane requires the blur to clear the focus flag"
        )
    return None


def focus_failure_reason(report: dict[str, object]) -> str | None:
    if report.get("device_probe_ran") is not True:
        return None
    before = report.get("app_focus_before")
    if before is not True:
        return (
            f"the managed host reported application_is_focused={before!r} before the window "
            "blur; the lane requires the focused page to report itself focused"
        )
    blur_failure = focus_blur_failure_reason(report.get("app_focus_blurred"))
    if blur_failure is not None:
        return blur_failure
    after = report.get("app_focus_after")
    if after is not True:
        return (
            f"the managed host reported application_is_focused={after!r} after the window "
            "focus; the lane requires the focus to set the focus flag"
        )
    delivered_before = as_int(report.get("focus_delivered_count_before"), 0)
    delivered = as_int(report.get("focus_delivered_count"), 0)
    if delivered <= delivered_before:
        return (
            f"the managed host delivered focus {delivered} time(s) after the window focus "
            f"and {delivered_before} time(s) before it; the lane requires the focus "
            "delivery count to increase"
        )
    return None


def pause_failure_reason(report: dict[str, object]) -> str | None:
    if report.get("device_probe_ran") is not True:
        return None
    delivered_before = as_int(report.get("pause_delivered_count_before"), 0)
    delivered = as_int(report.get("pause_delivered_count"), 0)
    if delivered <= delivered_before:
        return (
            f"the managed host delivered pause {delivered} time(s) after the window blur "
            f"and {delivered_before} time(s) before it; the lane requires the pause "
            "delivery count to increase"
        )
    return None


def managed_failure_reason(report: dict[str, object]) -> str | None:
    facts = scene_facts(report.get("console"))
    if facts is None:
        return (
            "the packaged web player published no unitas-scene-facts console line; the "
            "lane cannot see managedBoot or managedSceneObjectCount without it"
        )
    managed_boot = as_int(facts.get("managedBoot"), 0)
    if managed_boot != 1:
        carried = "no managedBoot" if "managedBoot" not in facts else f"managedBoot={managed_boot}"
        return (
            f"the unitas-scene-facts console line carries {carried}; the lane requires "
            "managedBoot=1 from the managed host that booted the scene"
        )
    managed_objects = as_int(facts.get("managedSceneObjectCount"), 0)
    if managed_objects <= 0:
        carried = (
            "no managedSceneObjectCount"
            if "managedSceneObjectCount" not in facts
            else f"managedSceneObjectCount={managed_objects}"
        )
        return (
            f"the unitas-scene-facts console line carries {carried}; the lane requires at "
            "least 1 scene object counted by managed code through the bindings"
        )
    native_objects = as_int(facts.get("sceneObjectCount"), 0)
    if managed_objects != native_objects:
        return (
            f"managed code counted {managed_objects} scene objects; the native runtime "
            f"reports {native_objects}; the lane requires the two counts to agree"
        )
    return script_failure_reason(facts)


def packaged_failure_reason(report: dict[str, object]) -> str | None:
    module_size = as_int(report.get("module_bytes"), 0)
    if module_size <= 0:
        return (
            "the lane recorded no packaged module size (module_bytes=0); the packaged "
            "web app carries no wasm module to measure"
        )
    boot_milliseconds = as_float(report.get("boot_milliseconds"), 0.0)
    if boot_milliseconds <= 0.0:
        return (
            "the lane recorded no boot time (boot_milliseconds=0); the browser driver "
            "never confirmed the packaged app booting"
        )
    return None


def canvas_rect_failure_reason(report: dict[str, object]) -> str | None:
    rect = report.get("canvas_rect")
    if not isinstance(rect, dict):
        return NO_CANVAS_REGION
    width = as_float(rect.get("width"), 0.0)
    height = as_float(rect.get("height"), 0.0)
    if width <= 0.0 or height <= 0.0:
        return (
            f"the canvas rect is {width:g}x{height:g} pixels; the lane requires a visible "
            "canvas region with a positive width and height"
        )
    return None


def present_failure_reason(report: dict[str, object]) -> str | None:
    status = report.get("present_status")
    if status is None:
        return (
            "the page published no presentStatus; the presentation status of the last "
            "frame is unproven"
        )
    if as_int(status, -1) != 0:
        return f"the page reports presentStatus={status}; the lane requires 0"
    return None


def pointer_failure_reason(report: dict[str, object]) -> str | None:
    if report.get("pointer_observed") is not True:
        return (
            "the dispatched pointer was never observed on the page "
            f"(pointer_mode={report.get('pointer_mode')}, pointer=("
            f"{report.get('pointer_x')}, {report.get('pointer_y')})); the pointer delivery "
            "is unproven"
        )
    return None


def served_header_value(report: dict[str, object], group: str, name: str) -> str:
    served = report.get("served_headers")
    if not isinstance(served, dict):
        return ""
    section = served.get(group)
    if not isinstance(section, dict):
        return ""
    return str(section.get(name, ""))


def served_headers_failure_reason(report: dict[str, object]) -> str | None:
    opener = served_header_value(report, "index", "cross_origin_opener_policy")
    if opener != "same-origin":
        return (
            f"the served index page carries Cross-Origin-Opener-Policy {opener!r}; "
            "the lane requires same-origin"
        )
    embedder = served_header_value(report, "index", "cross_origin_embedder_policy")
    if embedder != "require-corp":
        return (
            f"the served index page carries Cross-Origin-Embedder-Policy {embedder!r}; "
            "the lane requires require-corp"
        )
    wasm_path = served_header_value(report, "wasm", "path")
    content_type = served_header_value(report, "wasm", "content_type")
    if content_type != "application/wasm":
        return (
            f"the served wasm module {wasm_path or '(no packaged .wasm file)'} carries "
            f"Content-Type {content_type!r}; the lane requires application/wasm"
        )
    js_path = served_header_value(report, "js", "path")
    cache_control = served_header_value(report, "js", "cache_control")
    if cache_control != "no-store":
        return (
            f"the served script {js_path or '(no packaged .js file)'} carries Cache-Control "
            f"{cache_control!r}; the lane requires no-store"
        )
    return None


def mouse_button_failure_reason(report: dict[str, object]) -> str | None:
    buttons = report.get("mouse_buttons")
    entries = buttons if isinstance(buttons, list) else []
    observed: dict[str, dict[str, object]] = {}
    for entry in entries:
        if isinstance(entry, dict):
            observed[str(entry.get("button", ""))] = {str(key): item for key, item in entry.items()}
    for name in MOUSE_BUTTON_NAMES:
        entry = observed.get(name)
        if entry is None:
            return (
                f"the lane report carries no {name} mouse button observation; the lane "
                f"requires {', '.join(MOUSE_BUTTON_NAMES)}"
            )
        if entry.get("pressed") is not True:
            return f"the {name} mouse button never registered as pressed"
        if entry.get("released") is not True:
            return f"the {name} mouse button never registered as released"
        mode = str(entry.get("mode", INPUT_MODE_NONE))
        if mode != INPUT_MODE_TRUSTED:
            return (
                f"the {name} mouse button was observed only through the {mode} fallback; "
                f"the lane requires {INPUT_MODE_TRUSTED}"
            )
    return None


def prefs_isolation_failure_reason(report: dict[str, object]) -> str | None:
    isolation = report.get("prefs_isolation")
    if not isinstance(isolation, dict) or not isolation:
        return None
    if isolation.get("crossRead") is True:
        return (
            "the second project identity read the first identity's preference value; the "
            "two identities share one storage store"
        )
    if isolation.get("originalIntact") is not True:
        return (
            "the first project identity lost its own preference value once the second "
            "identity wrote to the store; the two identities share one storage store"
        )
    if not str(isolation.get("otherValue", "")):
        return (
            "the second project identity kept no preference value of its own; an isolated "
            "identity must store its own value"
        )
    return None


def _prefs_storage_observed_reason(
    report: dict[str, object], state: dict[str, object]
) -> str | None:
    reason = as_int(state.get("reason"), 0)
    if reason != PREFS_FAILURE_PERMISSION_DENIED:
        return (
            f"the browser storage that refused access reported reason {reason}; the lane "
            f"requires {PREFS_FAILURE_PERMISSION_DENIED} (permission denied)"
        )
    if as_int(report.get("blocked_storage_console_error_count"), 0) < 1:
        return (
            "the blocked storage scenario produced no console error; the storage-denied "
            "diagnostic never fired, so the lane cannot prove the player reported the "
            "failure instead of staying silent"
        )
    return None


def prefs_storage_failure_reason(report: dict[str, object]) -> str | None:
    state = report.get("prefs_storage_failure")
    if not isinstance(state, dict) or not state:
        return None
    if state.get("observed") is True:
        return _prefs_storage_observed_reason(report, state)
    if state.get("installed") is True:
        return (
            "the shadowed browser storage was installed but the page still reported the "
            "preferences as loaded; a store that refuses access must be reported as a "
            f"storage failure (reason {PREFS_FAILURE_PERMISSION_DENIED}), not as no data yet"
        )
    if not str(state.get("note", "")).strip():
        return (
            "the lane observed no blocked-storage failure and recorded no reason why the "
            "browser could not induce one"
        )
    return None


def prefs_persistence_failure_reason(report: dict[str, object]) -> str | None:
    prefs = report.get("prefs_persistence")
    state = prefs if isinstance(prefs, dict) else {}
    write_status = as_int(state.get("write_status"), -1)
    if write_status != 0:
        return f"the preferences write returned status {write_status}; the lane requires 0"
    if state.get("reloaded") is not True:
        return "the page never reloaded after the preferences write; the lane requires a reload"
    value = str(state.get("value", ""))
    read_after_reload = str(state.get("read_after_reload", ""))
    if read_after_reload != value:
        return (
            f"the preferences value {value!r} read back as {read_after_reload!r} after "
            "the page reload"
        )
    if state.get("stable") is not True:
        return "the page never reported the preferences value as stable across the reload"
    if state.get("prefs_loaded") is not True:
        return "the page never reported the preferences as loaded after the reload"
    return prefs_isolation_failure_reason(report)


def audio_ticks(report: dict[str, object]) -> list[tuple[float, float]]:
    audio = report.get("audio")
    if not isinstance(audio, dict):
        return []
    ticks = audio.get("ticks")
    if not isinstance(ticks, list):
        return []
    measured: list[tuple[float, float]] = []
    for tick in ticks:
        if not isinstance(tick, dict):
            continue
        at = optional_number(tick.get("t"))
        peak = optional_number(tick.get("peak"))
        if at is None or peak is None:
            continue
        measured.append((at, peak))
    return measured


def audio_tone_samples(report: dict[str, object]) -> list[tuple[float, float, float]]:
    audio = report.get("audio")
    if not isinstance(audio, dict):
        return []
    ticks = audio.get("ticks")
    if not isinstance(ticks, list):
        return []
    measured: list[tuple[float, float, float]] = []
    for tick in ticks:
        if not isinstance(tick, dict):
            continue
        at = optional_number(tick.get("t"))
        expected = optional_number(tick.get("tone"))
        if expected is None:
            expected = optional_number(tick.get("tone_energy"))
        wrong = optional_number(tick.get("wrong_tone"))
        if wrong is None:
            wrong = optional_number(tick.get("wrong_tone_energy"))
        if at is None or expected is None or wrong is None:
            continue
        measured.append((at, expected, wrong))
    return measured


def _audio_oracle_reason(report: dict[str, object]) -> str | None:
    audio = report.get("audio")
    errors = audio.get("errors") if isinstance(audio, dict) else None
    detail = "; ".join(str(entry) for entry in errors) if isinstance(errors, list) else ""
    if not isinstance(audio, dict) or audio.get("present") is not True:
        return (
            "the page published no audio oracle; the browser never installed the "
            f"measurement hook{f': {detail}' if detail else ''}"
        )
    return None


def _audio_context_reason(report: dict[str, object]) -> str | None:
    audio = report.get("audio")
    contexts = audio.get("contexts") if isinstance(audio, dict) else None
    if isinstance(contexts, int) and contexts <= 0:
        return "the page created no AudioContext; the engine never opened the browser audio graph"
    return None


def _audio_measurement_reason(measured: list[tuple[float, float]]) -> str | None:
    if len(measured) < AUDIO_MIN_TICKS:
        return (
            f"the audio oracle recorded {len(measured)} energy tick(s) inside the "
            f"observation window; at least {AUDIO_MIN_TICKS} are required to judge "
            "the engine's output"
        )
    peak = max(value for _at, value in measured)
    if peak <= AUDIO_ENERGY_FLOOR:
        return (
            f"the measured audio peak is {peak:.6f} at or below the energy floor "
            f"{AUDIO_ENERGY_FLOOR:.6f}; the engine produced no audible output"
        )
    return None


def _audio_edge_reason(measured: list[tuple[float, float]]) -> str | None:
    leading = measured[:AUDIO_EDGE_SILENCE_TICKS]
    if any(value <= AUDIO_ENERGY_FLOOR for _at, value in leading):
        return (
            "the engine's output began with silence inside the observation window; "
            "the cooked clip must be audible from the start of the measured window"
        )
    trailing = measured[-AUDIO_EDGE_SILENCE_TICKS:]
    if any(value <= AUDIO_ENERGY_FLOOR for _at, value in trailing):
        return (
            "the engine's output ended with silence inside the observation window; "
            "the cooked clip must stay audible through the end of the measured window"
        )
    return None


def _audio_continuity_reason(measured: list[tuple[float, float]]) -> str | None:
    if not measured:
        return None
    sounding = [at for at, value in measured if value > AUDIO_ENERGY_FLOOR]
    gaps = [later - earlier for earlier, later in itertools.pairwise(sounding)]
    longest = max(gaps, default=0.0)
    if longest > AUDIO_MAX_SILENT_RUN_MS:
        return (
            f"the engine's output fell silent for {longest:.0f}ms while the clip "
            f"played; the lane allows at most {AUDIO_MAX_SILENT_RUN_MS:.0f}ms"
        )
    sounding_fraction = len(sounding) / len(measured)
    if sounding_fraction < AUDIO_MIN_SOUNDING_FRACTION:
        return (
            f"only {sounding_fraction:.0%} of the observation window carried audible "
            f"energy; at least {AUDIO_MIN_SOUNDING_FRACTION:.0%} must stay above the "
            f"energy floor {AUDIO_ENERGY_FLOOR:.6f} (a single blip then silence fails)"
        )
    return None


def _audio_tone_reason(report: dict[str, object]) -> str | None:
    tones = audio_tone_samples(report)
    if not tones:
        return (
            "the audio oracle recorded no tone-identity samples; the lane requires "
            "Goertzel energy at the cooked clip's expected frequency across the window"
        )
    tone_peak = max(expected for _at, expected, _wrong in tones)
    wrong_peak = max(wrong for _at, _expected, wrong in tones)
    if tone_peak <= AUDIO_TONE_ENERGY_FLOOR:
        return (
            f"the measured energy at the cooked clip's {AUDIO_TONE_FREQUENCY_HZ:.0f} Hz "
            f"tone is {tone_peak:.6f} at or below the tone floor "
            f"{AUDIO_TONE_ENERGY_FLOOR:.6f}"
        )
    if tone_peak < wrong_peak * AUDIO_TONE_RATIO_MIN:
        return (
            f"the measured output carries the wrong tone: {AUDIO_TONE_FREQUENCY_HZ:.0f} Hz "
            f"energy {tone_peak:.6f} does not dominate {AUDIO_WRONG_TONE_FREQUENCY_HZ:.0f} Hz "
            f"energy {wrong_peak:.6f} by the required ratio {AUDIO_TONE_RATIO_MIN:.2f}"
        )
    return None


def audio_failure_reason(report: dict[str, object]) -> str | None:
    measured = audio_ticks(report)
    reasons = (
        _audio_oracle_reason(report),
        _audio_context_reason(report),
        _audio_measurement_reason(measured),
        _audio_edge_reason(measured),
        _audio_continuity_reason(measured),
        _audio_tone_reason(report),
    )
    for reason in reasons:
        if reason is not None:
            return reason
    return None


def report_failure_reason(report: dict[str, object]) -> str | None:
    missing = [name for name in REPORT_FIELDS if name not in report]
    if missing:
        return f"the lane report lacks fields: {', '.join(missing)}"
    frame_count = report["frame_count"]
    min_frames = report["min_frames"]
    console_error_count = report["console_error_count"]
    if not isinstance(frame_count, int):
        return "the lane report frame_count is not an integer"
    if not isinstance(min_frames, int):
        return "the lane report min_frames is not an integer"
    if not isinstance(console_error_count, int):
        return "the lane report console_error_count is not an integer"
    checks: tuple[tuple[bool, str], ...] = (
        (report["ok"] is not True, str(report["reason"]) or "the browser driver failed"),
        (
            report["booted"] is not True,
            "the web player never reported a boot; the wasm module did not start",
        ),
        (
            frame_count < min_frames,
            f"the web player advanced {frame_count} frames; at least {min_frames} are required",
        ),
        (
            console_error_count > 0,
            f"the browser console reported {console_error_count} error(s): "
            f"{report['console_errors']}",
        ),
        (
            as_int(report["exception_count"], 0) > 0,
            f"the page raised {report['exception_count']} uncaught exception(s): "
            f"{report['exceptions']}",
        ),
    )
    for failed, reason in checks:
        if failed:
            return reason
    return None


def lane_failures(report: dict[str, object], *, packaged: bool) -> list[tuple[str, str]]:
    checks: list[tuple[str, str | None]] = [
        ("web-driver", report_failure_reason(report)),
        ("web-pixels", pixel_failure_reason(report)),
        ("web-input", input_failure_reason(report)),
    ]
    if packaged:
        checks += [
            ("web-scene", scene_failure_reason(report)),
            ("web-clock", clock_failure_reason(report)),
            ("web-cooked", cooked_failure_reason(report)),
            ("web-managed", managed_failure_reason(report)),
            ("web-script-update", script_update_failure_reason(report)),
            ("web-packaged", packaged_failure_reason(report)),
            ("web-canvas-rect", canvas_rect_failure_reason(report)),
            ("web-present", present_failure_reason(report)),
            ("web-pointer", pointer_failure_reason(report)),
            ("web-audio", audio_failure_reason(report)),
            ("web-served-headers", served_headers_failure_reason(report)),
            ("web-mouse-buttons", mouse_button_failure_reason(report)),
            ("web-prefs-persistence", prefs_persistence_failure_reason(report)),
            ("web-prefs-storage-failure", prefs_storage_failure_reason(report)),
            ("web-input-gameplay", input_gameplay_failure_reason(report)),
            ("web-gamepad", gamepad_failure_reason(report)),
            ("web-focus", focus_failure_reason(report)),
            ("web-pause", pause_failure_reason(report)),
        ]
    return [(label, reason) for label, reason in checks if reason is not None]


def fold_failures(report: dict[str, object], failures: Sequence[tuple[str, str]]) -> None:
    report["ok"] = not failures
    report["reason"] = " | ".join(dict.fromkeys(reason for _label, reason in failures))


class WebRequestHandler(http.server.SimpleHTTPRequestHandler):
    root_dir: ClassVar[Path] = Path()
    request_log: ClassVar[list[str]] = []
    identity_override: ClassVar[tuple[str, str] | None] = None

    def __init__(
        self,
        request: socket.socket | tuple[bytes, socket.socket],
        client_address: tuple[str, int],
        server: socketserver.BaseServer,
        *,
        directory: str | os.PathLike[str] | None = None,
    ) -> None:
        super().__init__(
            request,
            client_address,
            server,
            directory=directory or str(self.root_dir),
        )

    def guess_type(self, path: str | os.PathLike[str]) -> str:
        return content_type_for(Path(path))

    def do_GET(self) -> None:
        path = self.path.split("?", 1)[0]
        if path == LANE_IDENTITY_PATH:
            self.serve_lane_identity()
            return
        if path == f"/{WEB_IDENTITY_FILE}":
            self.serve_identity_file()
            return
        super().do_GET()

    def served_identity(self) -> tuple[str, str]:
        override = type(self).identity_override
        if override is not None:
            return override
        try:
            text = (self.root_dir / WEB_IDENTITY_FILE).read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            return ("", "")
        return parse_identity(text)

    def serve_lane_identity(self) -> None:
        query = parse_qs(urlparse(self.path).query)
        company = query.get(IDENTITY_COMPANY_KEY, [""])[0]
        product = query.get(IDENTITY_PRODUCT_KEY, [""])[0]
        if company and product:
            type(self).identity_override = (company, product)
        else:
            type(self).identity_override = None
        served = self.served_identity()
        payload = json.dumps(
            {IDENTITY_COMPANY_KEY: served[0], IDENTITY_PRODUCT_KEY: served[1]}
        ).encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

    def serve_identity_file(self) -> None:
        override = type(self).identity_override
        if override is not None:
            payload = identity_payload(override[0], override[1])
        else:
            try:
                payload = (self.root_dir / WEB_IDENTITY_FILE).read_bytes()
            except OSError:
                self.send_error(404, f"the packaged app stages no {WEB_IDENTITY_FILE}")
                return
        self.send_response(200)
        self.send_header("Content-Type", "text/plain; charset=utf-8")
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

    def end_headers(self) -> None:
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        self.send_header("Cross-Origin-Embedder-Policy", "require-corp")
        path = self.path.split("?", 1)[0]
        if path.endswith(".js"):
            self.send_header("Cache-Control", "no-store")
        if path.endswith((UCSN_SUFFIX, UAUD_SUFFIX, WEB_SCENE_URL_NAME)):
            self.send_header("Cache-Control", "no-store")
        if path.endswith(WEB_IDENTITY_FILE):
            self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def log_request(self, code: str | int = "-", size: str | int = "-") -> None:
        self.request_log.append(
            f"{self.command}{REQUEST_LOG_METHOD_SEPARATOR}{self.path}"
            f"{REQUEST_LOG_SEPARATOR}{code} ({size} bytes)"
        )


def start_server(root: Path) -> tuple[http.server.ThreadingHTTPServer, int, list[str]]:
    access_log: list[str] = []

    class RootedWebRequestHandler(WebRequestHandler):
        root_dir: ClassVar[Path] = root
        request_log: ClassVar[list[str]] = access_log

    server = http.server.ThreadingHTTPServer((SERVER_HOST, 0), RootedWebRequestHandler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    port = int(server.server_address[1])
    return (server, port, access_log)


def write_report(report: dict[str, object]) -> None:
    LANE_DIR.mkdir(parents=True, exist_ok=True)
    REPORT_PATH.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


def emscripten_build_env() -> dict[str, str]:
    compat_root = prepare_binaryen_compat(
        BINARYEN_COMPAT_ROOT,
        BINARYEN_REAL_BIN,
        WASM_OPT_FILTER,
    )
    return {
        **EMSCRIPTEN_ENV,
        "EM_BINARYEN_ROOT": str(compat_root),
        REAL_WASM_OPT_ENV: str(BINARYEN_REAL_BIN / "wasm-opt"),
    }


def msbuild_exec_env() -> dict[str, str]:
    temp_root = Path.home() / ".cache" / "unitas" / "verify-tmp"
    temp_root.mkdir(parents=True, exist_ok=True)
    temp_root.chmod(0o700)
    return {**os.environ, "TMPDIR": str(temp_root)}


def run_build_gates() -> int:
    rc, _ = run_step(
        "build-wasm-module",
        (
            "cargo",
            "build",
            "-p",
            WEB_MODULE_PACKAGE,
            "--release",
            "--target",
            WEB_TARGET,
        ),
        BUILD_BUDGET_SECONDS,
        env=emscripten_build_env(),
    )
    if rc != 0:
        return rc
    rc, _ = run_step(
        "publish-web-host",
        (
            "dotnet",
            "publish",
            WEB_HOST_PROJECT,
            "-c",
            "Release",
            "-p:UnitasWebHost=true",
        ),
        PUBLISH_BUDGET_SECONDS,
        env=msbuild_exec_env(),
    )
    if rc != 0:
        return rc
    rc, _ = run_step(
        "build-player",
        ("cargo", "build", "-p", BUILD_PACKAGE, "--bin", "unitas-player"),
        BUILD_BUDGET_SECONDS,
    )
    return rc


def run_driver(url: str, screenshot: Path, console_log: Path) -> tuple[int, str]:
    return run_step(
        "web-driver",
        driver_command(url, screenshot, console_log),
        DRIVER_BUDGET_SECONDS,
    )


def prepare_packaged_app(budget_seconds: float) -> tuple[Path | None, float]:
    publish_started = time.monotonic()
    shutil.rmtree(APP_DIR, ignore_errors=True)
    APP_DIR.mkdir(parents=True, exist_ok=True)
    rc, _ = run_step(
        "package-web",
        (
            str(PLAYER_BINARY),
            PLAYER_PACKAGE_FLAG,
            str(APP_DIR),
            SCENE_FLAG,
            str(MARBLE_RUSH_SCENE),
        ),
        budget_seconds,
    )
    publish_seconds = time.monotonic() - publish_started
    if rc != 0:
        return None, publish_seconds
    root = find_web_root(APP_DIR)
    if root is None:
        sys.stderr.write(
            f"FAIL verify-web (package-web): the packaged web app at {APP_DIR} carries no "
            f"{WEB_INDEX_HTML}; the packaging step must stage the web player "
            f"({POLICY_CITATION})\n"
        )
        return None, publish_seconds
    reason = web_root_failure_reason(root)
    if reason is not None:
        sys.stderr.write(f"FAIL verify-web (package-web): {reason} ({POLICY_CITATION})\n")
        return None, publish_seconds
    return root, publish_seconds


def run_web_lane(budget_seconds: float = DEFAULT_BUDGET_SECONDS) -> int:
    sys.stdout.write(metadata_text() + "\n")
    rc = run_build_gates()
    if rc != 0:
        return rc
    root, publish_seconds = prepare_packaged_app(budget_seconds)
    if root is None:
        return 1
    server, port, request_log = start_server(root)
    url = f"http://{SERVER_HOST}:{port}/{WEB_INDEX_HTML}"
    module_size = packaged_module_bytes(root)
    served: dict[str, object] = {}
    try:
        _rc, output = run_driver(url, SCREENSHOT_PATH, CONSOLE_LOG_PATH)
        served = capture_served_headers(port, root)
    finally:
        server.shutdown()
        server.server_close()
    verdict = parse_driver_verdict(output)
    if verdict is None:
        sys.stderr.write(
            "FAIL verify-web (web-driver): the browser driver reported no verdict; "
            f"a driver that cannot report is a broken driver ({GATE_SCRIPT_CITATION})\n"
        )
        write_report(
            build_report(
                {},
                url,
                request_log,
                packaged=PackagedAppFacts(module_size, publish_seconds),
                served_headers=served,
            )
        )
        return 1
    report = build_report(
        verdict,
        url,
        request_log,
        packaged=PackagedAppFacts(module_size, publish_seconds),
        served_headers=served,
    )
    report.update(analyze_verdict_screenshot(verdict))
    failures = lane_failures(report, packaged=True)
    fold_failures(report, failures)
    write_report(report)
    for label, reason in failures:
        sys.stderr.write(f"FAIL verify-web ({label}): {reason} ({POLICY_CITATION})\n")
    if failures:
        return 1
    write_lane_success(report)
    return 0


def write_lane_success(report: dict[str, object]) -> None:
    facts = scene_facts(report.get("console")) or {}
    rect = report.get("canvas_rect")
    rect_size = f"{rect.get('width')}x{rect.get('height')}" if isinstance(rect, dict) else "unknown"
    sys.stdout.write(
        f"OK verify-web (web-driver): the packaged web player booted the wasm module in "
        f"headless Chrome and advanced {report['frame_count']} frames "
        f"(at least {report['min_frames']} required), with {report['console_error_count']} "
        f"console error(s); the first frame to the {report['min_frames']}th frame took "
        f"{report['elapsed_seconds']:.3f}s ({report['frames_per_second']:.1f} frames per "
        f"second observed, not a threshold)\n"
    )
    sys.stdout.write(
        f"OK verify-web (web-cooked): the browser fetched the cooked startup payload "
        f"{cooked_request_path(report)} over HTTP and the packaged player never touched a "
        f"raw .unity scene\n"
    )
    sys.stdout.write(
        f"OK verify-web (web-scene): the packaged player loaded a scene with "
        f"{facts.get('sceneObjectCount')} objects (scene_ready={facts.get('sceneReady')})\n"
    )
    sys.stdout.write(
        f"OK verify-web (web-pixels): the {report['canvas_width']}x{report['canvas_height']} "
        f"canvas screenshot carries {canvas_percent(report):.2f}% "
        f"non-dominant pixels (at least {MIN_NON_DOMINANT_FRACTION * 100:.1f}% required)\n"
    )
    sys.stdout.write(
        f"OK verify-web (web-input): a {report['real_input_mode']} Space key flipped "
        f"keyState {report['key_state_before']} -> {report['key_state_down']} -> "
        f"{report['key_state_up']} (real_input_observed={report['real_input_observed']})\n"
    )
    sys.stdout.write(
        f"OK verify-web (web-clock): nativeProfilerMs advanced from "
        f"{report['native_profiler_ms_first']} to {report['native_profiler_ms_second']}\n"
    )
    sys.stdout.write(
        f"OK verify-web (web-gamepad): the managed host observed the browser gamepad as "
        f"connected (gamepad_connected={report['gamepad_connected']}) and reported the "
        f"pressed button (gamepad_button_observed={report['gamepad_button_observed']}) and "
        f"the moved axis (gamepad_axis_observed={report['gamepad_axis_observed']}) through "
        f"the scene-facts channel\n"
    )
    sys.stdout.write(
        f"OK verify-web (web-focus): the managed host flipped its focus flag across the "
        f"window blur and focus (application_is_focused "
        f"{report['app_focus_before']} -> {report['app_focus_blurred']} -> "
        f"{report['app_focus_after']}) and delivered focus to the packaged game scripts "
        f"{report['focus_delivered_count']} time(s), up from "
        f"{report['focus_delivered_count_before']}\n"
    )
    sys.stdout.write(
        f"OK verify-web (web-pause): the managed host delivered pause to the packaged game "
        f"scripts {report['pause_delivered_count']} time(s), up from "
        f"{report['pause_delivered_count_before']}\n"
    )
    sys.stdout.write(
        f"OK verify-web (web-canvas-rect): the page exposed a "
        f"{rect_size} canvas region and the pixel capture is that region alone\n"
    )
    sys.stdout.write(
        f"OK verify-web (web-present): the page reports presentStatus={report['present_status']}\n"
    )
    sys.stdout.write(
        f"OK verify-web (web-pointer): a {report['pointer_mode']} pointer move was observed "
        f"at ({report['pointer_x']}, {report['pointer_y']})\n"
    )
    audio = report.get("audio")
    audio = audio if isinstance(audio, dict) else {}
    ticks = audio_ticks(report)
    peak = max((value for _at, value in ticks), default=0.0)
    tones = audio_tone_samples(report)
    tone_peak = max((expected for _at, expected, _wrong in tones), default=0.0)
    sys.stdout.write(
        f"OK verify-web (web-audio): the browser audio oracle measured continuous "
        f"audible energy (peak {peak:.6f}, floor {AUDIO_ENERGY_FLOOR:.6f}) and "
        f"{AUDIO_TONE_FREQUENCY_HZ:.0f} Hz tone energy {tone_peak:.6f} over "
        f"{len(ticks)} tick(s) after a {audio.get('gesture', INPUT_MODE_NONE)} "
        f"gesture; context state '{audio.get('state', 'none')}' is diagnostic only\n"
    )
    sys.stdout.write(
        f"OK verify-web (web-managed): the managed host booted and drove the scene load "
        f"(managedBoot={facts.get('managedBoot')}), counting "
        f"{facts.get('managedSceneObjectCount')} scene object(s) through the bindings, the "
        f"same count the native runtime reports, and initialized "
        f"{facts.get(SCRIPT_INITIALIZED_COUNT_KEY)} scene-bound packaged game script(s) "
        f"(Awake/OnEnable/Start) out of "
        f"{facts.get(SCRIPT_SCENE_BOUND_COUNT_KEY)} bound to a native scene entity with "
        f"{facts.get(SCRIPT_LIFECYCLE_FAULT_COUNT_KEY)} lifecycle fault(s); the packaged "
        f"app ships {report['module_bytes']} bytes of wasm and rendered its first frame "
        f"{report['boot_milliseconds']:.0f}ms after page navigation start\n"
    )
    sys.stdout.write(
        f"OK verify-web (web-budgets): the packaged app ships {report['module_bytes']} "
        f"bytes of wasm against the committed ceiling of {MODULE_BYTES_CEILING} (15 MB), "
        f"and the cold first frame landed {report['boot_milliseconds']:.0f}ms after page "
        f"navigation start against the committed ceiling of {COLD_FIRST_FRAME_CEILING_MS}ms "
        f"(the full driver run took {report['duration_seconds']:.1f}s and the publish step "
        f"{report['publish_seconds']:.1f}s, reported separately); "
        f"both ceilings are informational and do not gate the lane\n"
    )
    sys.stdout.write(
        f"OK verify-web (web-served-headers): the lane's own server answered the index page "
        f"with Cross-Origin-Opener-Policy "
        f"{served_header_value(report, 'index', 'cross_origin_opener_policy')} and "
        f"Cross-Origin-Embedder-Policy "
        f"{served_header_value(report, 'index', 'cross_origin_embedder_policy')}, served the "
        f"wasm module {served_header_value(report, 'wasm', 'path')} as "
        f"{served_header_value(report, 'wasm', 'content_type')} and the script "
        f"{served_header_value(report, 'js', 'path')} with Cache-Control "
        f"{served_header_value(report, 'js', 'cache_control')}\n"
    )
    sys.stdout.write(
        f"OK verify-web (web-mouse-buttons): the page registered a press and a release for "
        f"{report['mouse_button_summary']}\n"
    )
    prefs = report.get("prefs_persistence")
    prefs_state = prefs if isinstance(prefs, dict) else {}
    sys.stdout.write(
        f"OK verify-web (web-prefs-persistence): the preference "
        f"{prefs_state.get('key')} survived the page reload "
        f"(write_status={prefs_state.get('write_status')}, "
        f"reloaded={prefs_state.get('reloaded')}, stable={prefs_state.get('stable')}, "
        f"prefs_loaded={prefs_state.get('prefs_loaded')})\n"
    )
    isolation = report.get("prefs_isolation")
    isolation_state = isolation if isinstance(isolation, dict) else {}
    original = isolation_state.get("originalIdentity")
    other = isolation_state.get("otherIdentity")
    original_name = (
        f"{original.get('company')}/{original.get('product')}"
        if isinstance(original, dict)
        else "unknown"
    )
    other_name = (
        f"{other.get('company')}/{other.get('product')}" if isinstance(other, dict) else "unknown"
    )
    sys.stdout.write(
        f"OK verify-web (web-prefs-identity): the identity {original_name} kept its own "
        f"preference value {isolation_state.get('originalValue')!r} across the reload and "
        f"after the second identity {other_name} wrote its own value "
        f"{isolation_state.get('otherValue')!r}; the second identity read an empty store "
        f"(cross_read={isolation_state.get('crossRead')}) and the first identity's value "
        f"survived the second identity's write "
        f"(original_intact={isolation_state.get('originalIntact')})\n"
    )
    storage = report.get("prefs_storage_failure")
    storage_state = storage if isinstance(storage, dict) else {}
    sys.stdout.write(
        f"OK verify-web (web-prefs-storage-failure): a browser storage that refuses access "
        f"was reported as a storage failure and not as no data yet "
        f"(observed={storage_state.get('observed')}, reason={storage_state.get('reason')}, "
        f"blocked_storage_console_error_count="
        f"{report.get('blocked_storage_console_error_count')})\n"
    )
    sys.stdout.write("OK verify-web\n")


def run_self_check() -> int:
    SELF_CHECK_DIR.mkdir(parents=True, exist_ok=True)
    (SELF_CHECK_DIR / WEB_INDEX_HTML).write_text(SELF_CHECK_HTML, encoding="utf-8")
    server, port, _request_log = start_server(SELF_CHECK_DIR)
    url = f"http://{SERVER_HOST}:{port}/{WEB_INDEX_HTML}"
    try:
        _rc, output = run_driver(
            url,
            LANE_DIR / "self-check.png",
            LANE_DIR / "self-check-console.log",
        )
    finally:
        server.shutdown()
        server.server_close()
    verdict = parse_driver_verdict(output)
    if verdict is None:
        sys.stderr.write(
            "FAIL verify-web (self-check): the browser driver reported no verdict; "
            f"a driver that cannot report is a broken driver ({GATE_SCRIPT_CITATION})\n"
        )
        return 1
    report = build_report(verdict, url, [])
    report.update(analyze_verdict_screenshot(verdict))
    failures = lane_failures(report, packaged=False)
    for label, reason in failures:
        sys.stderr.write(f"FAIL verify-web (self-check {label}): {reason} ({POLICY_CITATION})\n")
    if failures:
        return 1
    sys.stdout.write(
        f"OK verify-web (self-check): the browser driver drove a stub page to "
        f"{report['frame_count']} frames with {report['console_error_count']} console "
        f"error(s), a {report['canvas_width']}x{report['canvas_height']} canvas with "
        f"{canvas_percent(report):.2f}% non-dominant pixels, a "
        f"{report['real_input_mode']} Space key flipping keyState to "
        f"{report['key_state_down']} and back to {report['key_state_up']}, presentStatus="
        f"{report['present_status']}, and a {report['pointer_mode']} pointer move observed at "
        f"({report['pointer_x']}, {report['pointer_y']}); the self-check proves the CDP path "
        f"only, never the packaged player\n"
    )
    return 0


def run_verdict_command(path: Path) -> int:
    try:
        payload = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        sys.stderr.write(f"FAIL verify-web (verdict): the verdict file is unreadable: {error}\n")
        return 1
    if not isinstance(payload, dict):
        sys.stderr.write("FAIL verify-web (verdict): the verdict file carries no JSON object\n")
        return 1
    report = build_report(payload, str(payload.get("url", "")), [])
    failure = report_failure_reason(report)
    if failure is not None:
        sys.stderr.write(f"FAIL verify-web (verdict): {failure} ({POLICY_CITATION})\n")
        return 1
    sys.stdout.write(
        f"OK verify-web (verdict): the browser verdict advanced {report['frame_count']} "
        f"frames with {report['console_error_count']} console error(s)\n"
    )
    return 0


def main(argv: Sequence[str]) -> int:
    args = list(argv[1:])
    if not args:
        return run_web_lane()
    if args in (["--help"], ["-h"]):
        sys.stdout.write(help_text() + "\n")
        return 0
    if args == ["--metadata"]:
        sys.stdout.write(metadata_text() + "\n")
        return 0
    if args == ["--self-check"]:
        return run_self_check()
    if args[0] == "--verdict" and len(args) == VERDICT_ARG_COUNT:
        return run_verdict_command(Path(args[1]))
    sys.stderr.write(help_text() + "\n")
    return BAD_CLI_EXIT_CODE


if __name__ == "__main__":
    sys.exit(main(sys.argv))
