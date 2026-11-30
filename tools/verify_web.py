from __future__ import annotations

import http.server
import json
import os
import subprocess
import sys
import threading
import time
from pathlib import Path
from typing import TYPE_CHECKING, ClassVar

if TYPE_CHECKING:
    import socket
    import socketserver
    from collections.abc import Sequence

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
RAW_SCENE_SUFFIX = ".unity"
REQUEST_LOG_SEPARATOR = " -> "
REQUEST_LOG_METHOD_SEPARATOR = " "
WEB_INDEX_HTML = "index.html"
WEB_LOADER_JS = "unitas-loader.js"
FRAMEWORK_DIR = "_framework"
DOTNET_NATIVE_WASM = "dotnet.native.wasm"
WEB_HOST_PROJECT = "bridge/Unitas.PlayerHost.Web"
SERVER_HOST = "127.0.0.1"
MIN_FRAMES = 60
FRAME_DEADLINE_SECONDS = 30
DEFAULT_BUDGET_SECONDS = 180.0
BUILD_BUDGET_SECONDS = 900.0
PUBLISH_BUDGET_SECONDS = 600.0
DRIVER_BUDGET_SECONDS = 90.0
MODULE_BYTES_CEILING = 15728640
COLD_FIRST_FRAME_CEILING_MS = 3000
BAD_CLI_EXIT_CODE = 2
VERDICT_ARG_COUNT = 2
POLICY_CITATION = "docs/ralph-workflow-policy/verification-policy.md § Gate lanes"
TIMEOUT_CITATION = "docs/ralph-workflow-policy/verification-policy.md § Default requirements"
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
    "reason",
)

SCENE_FACTS_PREFIX = "unitas-scene-facts "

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
</head>
<body>
<div id="unitas-status">Running</div>
<script>
window.__unitas = { booted: true, frameCount: 0, error: null };
let frames = 0;
setInterval(() => {
  frames += 1;
  window.__unitas.frameCount = frames;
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
    try:
        completed = subprocess.run(
            list(command),
            cwd=REPO_ROOT,
            check=False,
            timeout=budget_seconds,
            capture_output=True,
            text=True,
            errors="replace",
            env=env,
        )
    except subprocess.TimeoutExpired:
        elapsed = time.monotonic() - started
        sys.stderr.write(
            f"FAIL verify-web ({label}): timed out after {elapsed:.2f}s "
            f"(budget {budget_seconds:.0f}s); a slow check is a defect to diagnose, "
            f"never a budget to raise ({TIMEOUT_CITATION})\n"
        )
        return (1, "")
    elapsed = time.monotonic() - started
    output = completed.stdout + completed.stderr
    if output:
        sys.stdout.write(output if output.endswith("\n") else output + "\n")
    sys.stdout.write(f"web-step {label} took {elapsed:.2f}s (exit {completed.returncode})\n")
    if completed.returncode != 0:
        cmd_str = " ".join(command)
        sys.stderr.write(
            f"FAIL verify-web ({label}): command {cmd_str} exited "
            f"{completed.returncode}; every declared lane must pass hard "
            f"when run ({POLICY_CITATION})\n"
        )
    return (completed.returncode, output)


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
    module_bytes: int = 0,
    publish_seconds: float = 0.0,
) -> dict[str, object]:
    console_errors = verdict.get("console_errors")
    exceptions = verdict.get("exceptions")
    console = verdict.get("console")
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
        "publish_seconds": as_float(publish_seconds, 0.0),
        "module_bytes": as_int(module_bytes, 0),
        "module_bytes_ceiling": MODULE_BYTES_CEILING,
        "boot_milliseconds": as_float(verdict.get("first_frame_milliseconds"), 0.0),
        "cold_first_frame_ceiling_ms": COLD_FIRST_FRAME_CEILING_MS,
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
            "scene through unitas_web_load_scene"
        )
    object_count = as_int(facts.get("sceneObjectCount"), 0)
    if object_count <= 0:
        return f"the loaded scene carries {object_count} objects; at least 1 is required"
    scene_ready = as_int(facts.get("sceneReady"), 0)
    if scene_ready != 1:
        return f"the runtime reports scene_ready={scene_ready}; the lane requires 1"
    input_before = as_float(facts.get("inputStateBefore"), 0.0)
    input_after = as_float(facts.get("inputStateAfter"), 0.0)
    if input_after == input_before:
        return (
            "injecting an input event did not change the runtime input state "
            f"({input_before} before, {input_after} after)"
        )
    frame_count = as_int(report.get("frame_count"), 0)
    if frame_count < as_int(report.get("min_frames"), MIN_FRAMES):
        return (
            f"the web player advanced {frame_count} frames after the scene load; "
            f"at least {as_int(report.get('min_frames'), MIN_FRAMES)} are required"
        )
    return None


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
    return None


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


class WebRequestHandler(http.server.SimpleHTTPRequestHandler):
    root_dir: ClassVar[Path] = Path()
    request_log: ClassVar[list[str]] = []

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


def run_build_gates() -> int:
    rc, _ = run_step(
        "build-wasm-module",
        ("cargo", "build", "-p", WEB_MODULE_PACKAGE, "--target", WEB_TARGET),
        BUILD_BUDGET_SECONDS,
        env=EMSCRIPTEN_ENV,
    )
    if rc != 0:
        return rc
    rc, _ = run_step(
        "publish-web-host",
        ("dotnet", "publish", WEB_HOST_PROJECT, "-c", "Release"),
        PUBLISH_BUDGET_SECONDS,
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
    try:
        _rc, output = run_driver(url, SCREENSHOT_PATH, CONSOLE_LOG_PATH)
    finally:
        server.shutdown()
        server.server_close()
    verdict = parse_driver_verdict(output)
    if verdict is None:
        sys.stderr.write(
            "FAIL verify-web (web-driver): the browser driver reported no verdict; "
            f"a driver that cannot report is a broken driver ({GATE_SCRIPT_CITATION})\n"
        )
        write_report(build_report({}, url, request_log, module_bytes=module_size))
        return 1
    report = build_report(
        verdict,
        url,
        request_log,
        module_bytes=module_size,
        publish_seconds=publish_seconds,
    )
    write_report(report)
    failures = (
        ("web-driver", report_failure_reason(report)),
        ("web-driver", scene_failure_reason(report)),
        ("web-cooked", cooked_failure_reason(report)),
        ("web-managed", managed_failure_reason(report)),
        ("web-packaged", packaged_failure_reason(report)),
    )
    for label, reason in failures:
        if reason is not None:
            sys.stderr.write(f"FAIL verify-web ({label}): {reason} ({POLICY_CITATION})\n")
            return 1
    facts = scene_facts(report.get("console")) or {}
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
        f"{facts.get('sceneObjectCount')} objects (scene_ready={facts.get('sceneReady')}) and "
        f"an injected input event moved the runtime input state from "
        f"{facts.get('inputStateBefore')} to {facts.get('inputStateAfter')}\n"
    )
    sys.stdout.write(
        f"OK verify-web (web-managed): the managed host booted and drove the scene load "
        f"(managedBoot={facts.get('managedBoot')}), counting "
        f"{facts.get('managedSceneObjectCount')} scene object(s) through the bindings, the "
        f"same count the native runtime reports; the packaged app ships "
        f"{report['module_bytes']} bytes of wasm and rendered its first frame "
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
    sys.stdout.write("OK verify-web\n")
    return 0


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
    failure = report_failure_reason(report)
    if failure is not None:
        sys.stderr.write(f"FAIL verify-web (self-check): {failure} ({POLICY_CITATION})\n")
        return 1
    sys.stdout.write(
        f"OK verify-web (self-check): the browser driver drove a stub page to "
        f"{report['frame_count']} frames with {report['console_error_count']} console "
        f"error(s); the self-check proves the CDP path only, never the packaged player\n"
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
