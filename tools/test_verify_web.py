from __future__ import annotations

import contextlib
import io
import json
import struct
import urllib.request
import zlib
from typing import TYPE_CHECKING
from unittest import mock

from tools import verify_web

if TYPE_CHECKING:
    from pathlib import Path

BAD_CLI_EXIT_CODE = 2
MIN_FRAMES = 60
COERCED_FRAME_COUNT = 60
COERCED_ELAPSED_SECONDS = 1.5
HTTP_OK = 200
MANAGED_BOOT = 1
NATIVE_SCENE_OBJECT_COUNT = 3
MANAGED_SCENE_OBJECT_COUNT = 3
MODULE_BYTES = 4096
FIRST_FRAME_MILLISECONDS = 420.0
DRIVER_DURATION_SECONDS = 2.0
LATE_DRIVER_DURATION_SECONDS = 31.5
PUBLISH_SECONDS = 7.5
WASM_FILE_BYTES = 104
CANVAS_EDGE = 100
CANVAS_PIXELS = CANVAS_EDGE * CANVAS_EDGE
PAINTED_BELOW_THRESHOLD = 49
PAINTED_AT_THRESHOLD = 50
PAINTED_ABOVE_THRESHOLD = 400
TINY_CANVAS_EDGE = 8
RGBA_CHANNELS = 4
RGB_CHANNELS = 3
BACKGROUND = (12, 34, 56)
WEB_HOST_CALLBACK_COUNT = 11
SCRIPT_UPDATE_COUNT = 34
PAINT = (200, 100, 50)
FIRST_PROFILER_MS = 10.0
SECOND_PROFILER_MS = 14.5
PNG_FILTER_TYPES = (0, 1, 2, 3, 4)
KEY_DOWN_STATE = 1
CANVAS_RECT = {"x": 0.0, "y": 0.0, "width": 100.0, "height": 100.0}
PRESENT_STATUS_OK = 0
POINTER_MODE_TRUSTED = "cdp-trusted"
MOUSE_BUTTON_NAMES = ("left", "middle", "right")
MOUSE_MODE_TRUSTED = "cdp-trusted"
MOUSE_MODE_UNTRUSTED = "synthetic-untrusted"
PREFS_KEY = "unity-web-prefs"
PREFS_VALUE = '{"quality":"high"}'
SCRIPT_INITIALIZED_COUNT = 2
SCRIPT_SCENE_BOUND_COUNT = 2
SCRIPT_LOAD_FAILURE = "the staged game assembly could not be loaded"


def mouse_buttons_verdict() -> list[dict[str, object]]:
    return [
        {
            "button": name,
            "index": index,
            "press_state": 1,
            "release_state": 0,
            "pressed": True,
            "released": True,
            "mode": MOUSE_MODE_TRUSTED,
            "note": "",
        }
        for index, name in enumerate(MOUSE_BUTTON_NAMES)
    ]


def prefs_verdict() -> dict[str, object]:
    return {
        "key": PREFS_KEY,
        "value": PREFS_VALUE,
        "write_status": 0,
        "reloaded": True,
        "read_after_reload": PREFS_VALUE,
        "stable": True,
        "prefs_loaded": True,
        "note": "",
    }


def served_headers() -> dict[str, object]:
    return {
        "index": {
            "cross_origin_opener_policy": "same-origin",
            "cross_origin_embedder_policy": "require-corp",
        },
        "wasm": {
            "path": "_framework/dotnet.native.wasm",
            "content_type": "application/wasm",
        },
        "js": {
            "path": "_framework/dotnet.js",
            "cache_control": "no-store",
        },
    }


def ok_verdict(frame_count: int = MIN_FRAMES) -> dict[str, object]:
    return {
        "ok": True,
        "reason": "",
        "url": "http://127.0.0.1:8000/index.html",
        "chrome": "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "frame_count": frame_count,
        "min_frames": MIN_FRAMES,
        "first_frame_count": 1,
        "elapsed_seconds": 1.5,
        "frames_per_second": 40.0,
        "booted": True,
        "error": None,
        "console_error_count": 0,
        "console_errors": [],
        "exception_count": 0,
        "exceptions": [],
        "console": [],
        "screenshot": "target/web-lane/screenshot.png",
        "screenshot_error": "",
        "console_log": "target/web-lane/console.log",
        "first_frame_milliseconds": 420.0,
        "driver_duration_seconds": 2.0,
        "mouse_buttons": mouse_buttons_verdict(),
        "prefs_persistence": prefs_verdict(),
    }


def facts_report(facts: dict[str, object]) -> dict[str, object]:
    verdict = ok_verdict()
    verdict["console"] = [f"unitas-scene-facts {json.dumps(facts)}"]
    return verify_web.build_report(
        verdict,
        "http://127.0.0.1:8000/index.html",
        [],
        packaged=verify_web.PackagedAppFacts(MODULE_BYTES, PUBLISH_SECONDS),
    )


def managed_scene_facts() -> dict[str, object]:
    return {
        "sceneObjectCount": NATIVE_SCENE_OBJECT_COUNT,
        "sceneReady": 1,
        "managedBoot": MANAGED_BOOT,
        "managedSceneObjectCount": MANAGED_SCENE_OBJECT_COUNT,
        "scriptInitializedCount": SCRIPT_INITIALIZED_COUNT,
        "scriptSceneBoundCount": SCRIPT_SCENE_BOUND_COUNT,
        "scriptLifecycleFaultCount": 0,
        "scriptLifecycleFailureReason": "",
        "scriptLoadFailureReason": "",
        "scriptUpdateCount": SCRIPT_UPDATE_COUNT,
    }


def test_scene_facts_without_a_script_update_count_fail_the_update_contract() -> None:
    facts = managed_scene_facts()
    del facts["scriptUpdateCount"]
    report = facts_report(facts)
    reason = verify_web.script_update_failure_reason(report)
    assert reason is not None
    assert "scriptUpdateCount" in reason
    assert "unitas-scene-facts" in reason


def test_scene_facts_with_a_zero_script_update_count_fail_the_update_contract() -> None:
    report = facts_report({**managed_scene_facts(), "scriptUpdateCount": 0})
    reason = verify_web.script_update_failure_reason(report)
    assert reason is not None
    assert "scriptUpdateCount=0" in reason


def test_scene_facts_with_a_script_update_count_pass_the_update_contract() -> None:
    report = facts_report({**managed_scene_facts(), "scriptUpdateCount": 34})
    assert verify_web.script_update_failure_reason(report) is None


def test_a_lane_report_without_scene_facts_fails_the_update_contract() -> None:
    report = verify_web.build_report(ok_verdict(), "u", [])
    reason = verify_web.script_update_failure_reason(report)
    assert reason is not None
    assert "unitas-scene-facts" in reason


def test_the_mime_map_covers_the_packaged_web_assets() -> None:
    assert verify_web.content_type_for(verify_web.LANE_DIR / "index.html") == (
        "text/html; charset=utf-8"
    )
    assert verify_web.content_type_for(verify_web.LANE_DIR / "unitas-loader.js") == (
        "text/javascript; charset=utf-8"
    )
    assert verify_web.content_type_for(verify_web.LANE_DIR / "module.wasm") == "application/wasm"
    assert verify_web.content_type_for(verify_web.LANE_DIR / "data.JSON") == "application/json"


def test_the_mime_map_falls_back_to_octet_stream_for_unknown_suffixes() -> None:
    assert verify_web.content_type_for(verify_web.LANE_DIR / "blob.bin") == (
        verify_web.DEFAULT_CONTENT_TYPE
    )


def test_repeated_header_values_combine_the_way_a_browser_reads_them() -> None:
    combined = verify_web.combine_header_values(
        [
            ("Content-Type", "application/wasm"),
            ("content-type", "application/wasm"),
            ("Cache-Control", "no-store"),
        ]
    )
    assert combined["content-type"] == "application/wasm, application/wasm"
    assert combined["cache-control"] == "no-store"


def test_the_driver_command_names_the_url_screenshot_console_log_and_thresholds() -> None:
    command = verify_web.driver_command(
        "http://127.0.0.1:9/index.html",
        verify_web.SCREENSHOT_PATH,
        verify_web.CONSOLE_LOG_PATH,
    )
    assert command[0] == "node"
    assert command[1] == str(verify_web.DRIVER_PATH)
    assert command[command.index("--url") + 1] == "http://127.0.0.1:9/index.html"
    assert command[command.index("--screenshot") + 1] == str(verify_web.SCREENSHOT_PATH)
    assert command[command.index("--console-log") + 1] == str(verify_web.CONSOLE_LOG_PATH)
    assert command[command.index("--min-frames") + 1] == str(verify_web.MIN_FRAMES)
    assert command[command.index("--timeout-seconds") + 1] == str(verify_web.FRAME_DEADLINE_SECONDS)


def test_the_driver_verdict_parser_reads_the_last_json_line() -> None:
    verdict = {"ok": True, "frame_count": 61}
    output = "chrome noise\nnoise {not json}\n" + json.dumps(verdict) + "\n"
    assert verify_web.parse_driver_verdict(output) == verdict


def test_the_driver_verdict_parser_rejects_output_without_a_json_object() -> None:
    assert verify_web.parse_driver_verdict("chrome noise only\n[]") is None


def test_the_lane_report_carries_every_declared_field() -> None:
    report = verify_web.build_report(ok_verdict(), "http://127.0.0.1:8000/index.html", [])
    for field in verify_web.REPORT_FIELDS:
        assert field in report
    assert report["lane"] == "verify-web"
    assert report["ok"] is True
    assert report["booted"] is True
    assert report["requests"] == []


def test_the_lane_report_coerces_scalar_fields_from_string_verdicts() -> None:
    verdict = ok_verdict()
    verdict["frame_count"] = "60"
    verdict["console_error_count"] = "0"
    verdict["elapsed_seconds"] = "1.5"
    report = verify_web.build_report(verdict, "http://127.0.0.1:8000/index.html", [])
    assert report["frame_count"] == COERCED_FRAME_COUNT
    assert report["console_error_count"] == 0
    assert report["elapsed_seconds"] == COERCED_ELAPSED_SECONDS


def test_a_complete_lane_report_passes_the_contract() -> None:
    report = verify_web.build_report(ok_verdict(), "http://127.0.0.1:8000/index.html", [])
    assert verify_web.report_failure_reason(report) is None


def test_a_lane_report_missing_fields_fails_the_contract() -> None:
    report = verify_web.build_report(ok_verdict(), "http://127.0.0.1:8000/index.html", [])
    del report["screenshot"]
    reason = verify_web.report_failure_reason(report)
    assert reason is not None
    assert "screenshot" in reason


def test_a_lane_report_that_never_booted_fails_the_contract() -> None:
    verdict = ok_verdict()
    verdict["ok"] = False
    verdict["booted"] = False
    verdict["reason"] = "the web player never reported a boot within 30s"
    report = verify_web.build_report(verdict, "http://127.0.0.1:8000/index.html", [])
    reason = verify_web.report_failure_reason(report)
    assert reason is not None
    assert "boot" in reason


def test_a_lane_report_below_the_frame_floor_fails_the_contract() -> None:
    report = verify_web.build_report(ok_verdict(frame_count=41), "u", [])
    reason = verify_web.report_failure_reason(report)
    assert reason is not None
    assert "41 frames" in reason


def test_a_lane_report_with_console_errors_fails_the_contract() -> None:
    verdict = ok_verdict()
    verdict["ok"] = True
    verdict["reason"] = ""
    verdict["console_error_count"] = 1
    verdict["console_errors"] = [{"type": "error", "text": "wasm boot failed"}]
    report = verify_web.build_report(verdict, "u", [])
    reason = verify_web.report_failure_reason(report)
    assert reason is not None
    assert "wasm boot failed" in reason


def test_a_lane_report_with_uncaught_exceptions_fails_the_contract() -> None:
    verdict = ok_verdict()
    verdict["ok"] = True
    verdict["reason"] = ""
    verdict["exception_count"] = 1
    verdict["exceptions"] = ["ReferenceError: missing"]
    report = verify_web.build_report(verdict, "u", [])
    reason = verify_web.report_failure_reason(report)
    assert reason is not None
    assert "ReferenceError" in reason


def test_the_web_root_is_found_next_to_the_index_or_one_level_down(tmp_path: Path) -> None:
    flat = tmp_path / "flat"
    flat.mkdir()
    (flat / verify_web.WEB_INDEX_HTML).write_text("<html></html>", encoding="utf-8")
    assert verify_web.find_web_root(flat) == flat
    nested = tmp_path / "nested" / "unitas-web"
    nested.mkdir(parents=True)
    (nested / verify_web.WEB_INDEX_HTML).write_text("<html></html>", encoding="utf-8")
    assert verify_web.find_web_root(tmp_path / "nested") == nested
    empty = tmp_path / "empty"
    empty.mkdir()
    assert verify_web.find_web_root(empty) is None


def test_the_packaged_app_needs_the_managed_host_payload_next_to_the_index(
    tmp_path: Path,
) -> None:
    root = tmp_path / "app"
    root.mkdir()
    (root / verify_web.WEB_INDEX_HTML).write_text("<html></html>", encoding="utf-8")
    reason = verify_web.web_root_failure_reason(root)
    assert reason is not None
    assert verify_web.FRAMEWORK_DIR in reason
    framework = root / verify_web.FRAMEWORK_DIR
    framework.mkdir()
    reason = verify_web.web_root_failure_reason(root)
    assert reason is not None
    assert verify_web.DOTNET_NATIVE_WASM in reason
    (framework / verify_web.DOTNET_NATIVE_WASM).write_bytes(b"\0asm")
    assert verify_web.web_root_failure_reason(root) is None
    (root / verify_web.WEB_LOADER_JS).write_text("// loader", encoding="utf-8")
    reason = verify_web.web_root_failure_reason(root)
    assert reason is not None
    assert verify_web.WEB_LOADER_JS in reason


def test_a_packaged_root_that_fails_the_contract_reports_no_root_and_a_publish_duration(
    tmp_path: Path,
) -> None:
    root = tmp_path / "app"
    root.mkdir()
    (root / verify_web.WEB_INDEX_HTML).write_text("<html></html>", encoding="utf-8")
    with (
        mock.patch.object(verify_web, "APP_DIR", root),
        mock.patch.object(verify_web, "run_step", return_value=(0, "")),
    ):
        packaged_root, publish_seconds = verify_web.prepare_packaged_app(1.0)
    assert packaged_root is None
    assert publish_seconds >= 0.0


def test_the_fixture_server_serves_the_app_and_records_requests(tmp_path: Path) -> None:
    (tmp_path / verify_web.WEB_INDEX_HTML).write_text("<html>ok</html>", encoding="utf-8")
    server, port, request_log = verify_web.start_server(tmp_path)
    try:
        assert port > 0
        with urllib.request.urlopen(f"http://{verify_web.SERVER_HOST}:{port}/index.html") as (
            response
        ):
            assert response.status == HTTP_OK
            assert response.headers.get_content_type() == "text/html"
            assert response.read() == b"<html>ok</html>"
    finally:
        server.shutdown()
        server.server_close()
    assert any("index.html" in line and "200" in line for line in request_log)


def test_the_lane_server_serves_the_payloads_without_revalidation(tmp_path: Path) -> None:
    (tmp_path / verify_web.WEB_INDEX_HTML).write_text("<html>ok</html>", encoding="utf-8")
    (tmp_path / "scene-b439.ucsn").write_bytes(b"cooked")
    scene_url_path = tmp_path / verify_web.WEB_SCENE_URL_NAME
    scene_url_path.write_text("Cooked/scene-b439.ucsn", encoding="utf-8")
    (tmp_path / "module.wasm").write_bytes(b"\x00asm")
    server, port, _request_log = verify_web.start_server(tmp_path)
    try:
        index = verify_web.served_response_headers(port, f"/{verify_web.WEB_INDEX_HTML}")
        assert index["cross-origin-opener-policy"] == "same-origin"
        assert index["cross-origin-embedder-policy"] == "require-corp"
        cooked = verify_web.served_response_headers(port, "/scene-b439.ucsn")
        assert cooked["cache-control"] == "no-store"
        scene_url = verify_web.served_response_headers(port, f"/{verify_web.WEB_SCENE_URL_NAME}")
        assert scene_url["cache-control"] == "no-store"
        wasm = verify_web.served_response_headers(port, "/module.wasm")
        assert wasm["content-type"] == "application/wasm"
    finally:
        server.shutdown()
        server.server_close()


def test_verify_web_main_passes_metadata_and_help_and_fails_unknown_flags() -> None:
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        assert verify_web.main(["verify_web.py", "--metadata"]) == 0
    assert "lane: make verify-web" in stdout.getvalue()
    assert "owner: platforms" in stdout.getvalue()
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        assert verify_web.main(["verify_web.py", "--help"]) == 0
    assert "usage: verify_web.py" in stdout.getvalue()
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        assert verify_web.main(["verify_web.py", "--unknown-flag"]) == BAD_CLI_EXIT_CODE
    assert "usage: verify_web.py" in stderr.getvalue()


def test_the_verdict_command_passes_a_sound_verdict_and_fails_a_broken_one(
    tmp_path: Path,
) -> None:
    sound = tmp_path / "verdict.json"
    sound.write_text(json.dumps(ok_verdict()), encoding="utf-8")
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        assert verify_web.main(["verify_web.py", "--verdict", str(sound)]) == 0
    assert "OK verify-web (verdict)" in stdout.getvalue()
    broken = tmp_path / "broken.json"
    broken.write_text(json.dumps({"ok": False}), encoding="utf-8")
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        assert verify_web.main(["verify_web.py", "--verdict", str(broken)]) == 1
    assert "FAIL verify-web (verdict)" in stderr.getvalue()
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        assert verify_web.main(["verify_web.py", "--verdict", str(tmp_path / "absent.json")]) == 1
    assert "unreadable" in stderr.getvalue()


def test_the_lane_report_records_the_module_size_the_first_frame_and_the_durations() -> None:
    report = verify_web.build_report(
        ok_verdict(),
        "http://127.0.0.1:8000/index.html",
        [],
        packaged=verify_web.PackagedAppFacts(MODULE_BYTES, PUBLISH_SECONDS),
    )
    assert report["module_bytes"] == MODULE_BYTES
    assert report["boot_milliseconds"] == FIRST_FRAME_MILLISECONDS
    assert report["duration_seconds"] == DRIVER_DURATION_SECONDS
    assert report["publish_seconds"] == PUBLISH_SECONDS
    assert "module_bytes" in verify_web.REPORT_FIELDS
    assert "boot_milliseconds" in verify_web.REPORT_FIELDS
    assert "publish_seconds" in verify_web.REPORT_FIELDS


def test_the_packaged_module_size_is_measured_from_the_staged_wasm(tmp_path: Path) -> None:
    root = tmp_path / "app"
    root.mkdir()
    (root / "dotnet.native.wasm").write_bytes(b"\0asm" + b"\0" * 100)
    assert verify_web.packaged_module_bytes(root) == WASM_FILE_BYTES
    assert verify_web.packaged_module_bytes(tmp_path / "absent") == 0


def test_scene_facts_with_a_managed_boot_and_a_matching_object_count_pass_the_contract() -> None:
    report = facts_report(managed_scene_facts())
    assert verify_web.managed_failure_reason(report) is None


def test_a_lane_report_without_scene_facts_fails_the_managed_contract() -> None:
    report = verify_web.build_report(ok_verdict(), "u", [])
    reason = verify_web.managed_failure_reason(report)
    assert reason is not None
    assert "unitas-scene-facts" in reason


def test_scene_facts_without_a_managed_boot_fail_the_managed_contract() -> None:
    facts = managed_scene_facts()
    del facts["managedBoot"]
    report = facts_report(facts)
    reason = verify_web.managed_failure_reason(report)
    assert reason is not None
    assert "managedBoot" in reason
    assert "unitas-scene-facts" in reason


def test_scene_facts_with_a_zero_managed_boot_fail_the_managed_contract() -> None:
    report = facts_report({**managed_scene_facts(), "managedBoot": 0})
    reason = verify_web.managed_failure_reason(report)
    assert reason is not None
    assert "managedBoot=0" in reason


def test_scene_facts_without_a_managed_object_count_fail_the_managed_contract() -> None:
    facts = managed_scene_facts()
    del facts["managedSceneObjectCount"]
    report = facts_report(facts)
    reason = verify_web.managed_failure_reason(report)
    assert reason is not None
    assert "managedSceneObjectCount" in reason
    assert "unitas-scene-facts" in reason


def test_scene_facts_with_a_zero_managed_object_count_fail_the_managed_contract() -> None:
    report = facts_report({**managed_scene_facts(), "managedSceneObjectCount": 0})
    reason = verify_web.managed_failure_reason(report)
    assert reason is not None
    assert "managedSceneObjectCount=0" in reason


def test_a_managed_object_count_that_disagrees_with_the_native_count_fails_the_contract() -> None:
    report = facts_report({**managed_scene_facts(), "managedSceneObjectCount": 2})
    reason = verify_web.managed_failure_reason(report)
    assert reason is not None
    assert "counted 2 scene objects" in reason
    assert "reports 3" in reason


def test_scene_facts_without_a_script_initialization_count_fail_the_managed_contract() -> None:
    facts = managed_scene_facts()
    del facts["scriptInitializedCount"]
    report = facts_report(facts)
    reason = verify_web.managed_failure_reason(report)
    assert reason is not None
    assert "scriptInitializedCount" in reason
    assert "unitas-scene-facts" in reason


def test_scene_facts_with_a_zero_script_initialization_count_fail_the_managed_contract() -> None:
    report = facts_report({**managed_scene_facts(), "scriptInitializedCount": 0})
    reason = verify_web.managed_failure_reason(report)
    assert reason is not None
    assert "scriptInitializedCount=0" in reason


def test_scene_facts_with_a_script_load_failure_reason_fail_the_managed_contract() -> None:
    report = facts_report(
        {
            **managed_scene_facts(),
            "scriptInitializedCount": 0,
            "scriptLoadFailureReason": SCRIPT_LOAD_FAILURE,
        }
    )
    reason = verify_web.managed_failure_reason(report)
    assert reason is not None
    assert "scriptLoadFailureReason" in reason
    assert SCRIPT_LOAD_FAILURE in reason


def test_scene_facts_without_a_script_scene_bound_count_fail_the_managed_contract() -> None:
    facts = managed_scene_facts()
    del facts["scriptSceneBoundCount"]
    report = facts_report(facts)
    reason = verify_web.managed_failure_reason(report)
    assert reason is not None
    assert "scriptSceneBoundCount" in reason
    assert "unitas-scene-facts" in reason


def test_scene_facts_whose_scene_bound_count_is_below_the_initialized_count_fail() -> None:
    report = facts_report(
        {
            **managed_scene_facts(),
            "scriptInitializedCount": 3,
            "scriptSceneBoundCount": 2,
        }
    )
    reason = verify_web.managed_failure_reason(report)
    assert reason is not None
    assert "scriptSceneBoundCount=2" in reason
    assert "scriptInitializedCount=3" in reason


def test_scene_facts_with_a_lifecycle_fault_fail_the_managed_contract() -> None:
    report = facts_report(
        {
            **managed_scene_facts(),
            "scriptLifecycleFaultCount": 1,
            "scriptLifecycleFailureReason": "ArenaController: faulted",
        }
    )
    reason = verify_web.managed_failure_reason(report)
    assert reason is not None
    assert "scriptLifecycleFaultCount=1" in reason
    assert "ArenaController: faulted" in reason


def test_scene_facts_with_an_initialized_game_script_pass_the_managed_contract() -> None:
    report = facts_report(
        {
            **managed_scene_facts(),
            "scriptInitializedCount": 1,
            "scriptSceneBoundCount": 1,
            "scriptLoadFailureReason": "",
        }
    )
    assert verify_web.managed_failure_reason(report) is None


def test_a_lane_report_without_a_packaged_module_size_fails_the_packaged_contract() -> None:
    report = verify_web.build_report(ok_verdict(), "u", [])
    reason = verify_web.packaged_failure_reason(report)
    assert reason is not None
    assert "module_bytes" in reason


def test_a_lane_report_without_a_boot_time_fails_the_packaged_contract() -> None:
    report = verify_web.build_report(
        ok_verdict(), "u", [], packaged=verify_web.PackagedAppFacts(MODULE_BYTES, 0.0)
    )
    report["boot_milliseconds"] = 0.0
    reason = verify_web.packaged_failure_reason(report)
    assert reason is not None
    assert "boot_milliseconds" in reason


def test_a_managed_lane_report_passes_the_packaged_contract() -> None:
    report = facts_report(managed_scene_facts())
    assert verify_web.packaged_failure_reason(report) is None


def test_boot_milliseconds_comes_from_the_driver_first_frame_not_the_wall_clock() -> None:
    report = verify_web.build_report(ok_verdict(), "u", [])
    assert report["boot_milliseconds"] == FIRST_FRAME_MILLISECONDS


def test_first_frame_milliseconds_exclude_screenshot_and_teardown_time() -> None:
    verdict = ok_verdict()
    verdict["first_frame_milliseconds"] = 420.0
    verdict["driver_duration_seconds"] = LATE_DRIVER_DURATION_SECONDS
    report = verify_web.build_report(verdict, "u", [])
    assert report["boot_milliseconds"] == FIRST_FRAME_MILLISECONDS
    boot_milliseconds = verify_web.as_float(report["boot_milliseconds"], 0.0)
    duration_milliseconds = verify_web.as_float(report["duration_seconds"], 0.0) * 1000.0
    assert boot_milliseconds < duration_milliseconds
    assert report["duration_seconds"] == LATE_DRIVER_DURATION_SECONDS


def test_the_lane_report_carries_a_publish_duration() -> None:
    report = verify_web.build_report(
        ok_verdict(), "u", [], packaged=verify_web.PackagedAppFacts(0, PUBLISH_SECONDS)
    )
    assert report["publish_seconds"] == PUBLISH_SECONDS


COOKED_SCENE_PATH = "/MarbleRush_Data/Cooked/scene-3f2a1b0c9d8e7f61.ucsn"


def cooked_report(requests: list[str]) -> dict[str, object]:
    report = facts_report(managed_scene_facts())
    report["requests"] = requests
    return report


def test_a_cooked_payload_request_that_returns_200_passes_the_cooked_contract() -> None:
    report = cooked_report(
        [
            f"GET /index.html -> {HTTP_OK} (2048 bytes)",
            f"GET {COOKED_SCENE_PATH} -> {HTTP_OK} (4096 bytes)",
        ]
    )
    assert verify_web.cooked_failure_reason(report) is None


def test_a_lane_without_a_cooked_payload_request_fails_the_cooked_contract() -> None:
    report = cooked_report(["GET /index.html -> 200 (2048 bytes)"])
    reason = verify_web.cooked_failure_reason(report)
    assert reason is not None
    assert "never requested the cooked startup payload" in reason


def test_a_non_200_cooked_payload_request_fails_the_cooked_contract() -> None:
    report = cooked_report([f"GET {COOKED_SCENE_PATH} -> 404 (0 bytes)"])
    reason = verify_web.cooked_failure_reason(report)
    assert reason is not None
    assert COOKED_SCENE_PATH.lstrip("/") in reason
    assert "404" in reason


def test_a_raw_unity_scene_request_fails_the_cooked_contract() -> None:
    report = cooked_report(
        [
            "GET /Assets/Scenes/MarbleRush.unity -> 200 (8192 bytes)",
            f"GET {COOKED_SCENE_PATH} -> {HTTP_OK} (4096 bytes)",
        ]
    )
    reason = verify_web.cooked_failure_reason(report)
    assert reason is not None
    assert "raw .unity scene" in reason
    assert "MarbleRush.unity" in reason


def test_scene_facts_with_a_zero_native_scene_object_count_fail_the_scene_contract() -> None:
    report = facts_report({**managed_scene_facts(), "sceneObjectCount": 0})
    reason = verify_web.scene_failure_reason(report)
    assert reason is not None
    assert "0 objects" in reason


def test_a_corrupt_artifact_boot_error_names_the_artifact_and_fails_the_contract() -> None:
    artifact = COOKED_SCENE_PATH.lstrip("/")
    verdict = ok_verdict()
    verdict["ok"] = False
    verdict["booted"] = False
    verdict["error"] = f"failed to fetch {artifact}"
    verdict["reason"] = f"the web player never booted: failed to fetch {artifact}"
    verdict["console_error_count"] = 1
    verdict["console_errors"] = [{"type": "error", "text": f"unitas fetch failed for {artifact}"}]
    verdict["console"] = [{"type": "error", "text": f"unitas fetch failed for {artifact}"}]
    report = verify_web.build_report(verdict, "u", [])
    reason = verify_web.report_failure_reason(report)
    assert reason is not None
    assert artifact in reason


def test_prepare_packaged_app_invokes_the_packaging_cli_with_the_sample_scene(
    tmp_path: Path,
) -> None:
    root = tmp_path / "app"
    (root / verify_web.FRAMEWORK_DIR).mkdir(parents=True)
    (root / verify_web.WEB_INDEX_HTML).write_text("<html></html>", encoding="utf-8")
    (root / verify_web.FRAMEWORK_DIR / verify_web.DOTNET_NATIVE_WASM).write_bytes(b"\0asm")
    commands: list[tuple[str, ...]] = []
    stale = root / verify_web.FRAMEWORK_DIR / "Microsoft.CodeAnalysis.CSharp.wasm"
    stale.write_bytes(b"\0asm")

    def record_run_step(label: str, command: tuple[str, ...], budget: float) -> tuple[int, str]:
        del label, budget
        commands.append(tuple(command))
        assert not stale.exists()
        (root / verify_web.FRAMEWORK_DIR).mkdir(parents=True, exist_ok=True)
        (root / verify_web.WEB_INDEX_HTML).write_text("<html></html>", encoding="utf-8")
        (root / verify_web.FRAMEWORK_DIR / verify_web.DOTNET_NATIVE_WASM).write_bytes(b"\0asm")
        return (0, "")

    with (
        mock.patch.object(verify_web, "APP_DIR", root),
        mock.patch.object(verify_web, "run_step", record_run_step),
    ):
        packaged_root, _publish_seconds = verify_web.prepare_packaged_app(1.0)
    assert packaged_root == root
    assert commands == [
        (
            str(verify_web.PLAYER_BINARY),
            verify_web.PLAYER_PACKAGE_FLAG,
            str(root),
            verify_web.SCENE_FLAG,
            str(verify_web.MARBLE_RUSH_SCENE),
        )
    ]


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


def filter_row(filter_type: int, row: bytes, previous: bytes, channels: int) -> bytes:
    out = bytearray([filter_type])
    for index, value in enumerate(row):
        left = row[index - channels] if index >= channels else 0
        above = previous[index]
        upper_left = previous[index - channels] if index >= channels else 0
        predictors = {
            0: 0,
            1: left,
            2: above,
            3: (left + above) // 2,
            4: paeth_predictor(left, above, upper_left),
        }
        out.append((value - predictors[filter_type]) % 256)
    return bytes(out)


def png_chunk(kind: bytes, payload: bytes) -> bytes:
    checksum = zlib.crc32(kind + payload) & 0xFFFFFFFF
    return struct.pack(">I", len(payload)) + kind + payload + struct.pack(">I", checksum)


COLOR_TYPE_BY_CHANNELS = {1: 0, 2: 4, 3: 2, 4: 6}


def png_bytes(
    width: int,
    height: int,
    pixels: bytes,
    channels: int = RGBA_CHANNELS,
    filter_type: int = 0,
) -> bytes:
    stride = width * channels
    previous = bytes(stride)
    scanlines = bytearray()
    for row_index in range(height):
        row = pixels[row_index * stride : (row_index + 1) * stride]
        scanlines += filter_row(filter_type, row, previous, channels)
        previous = row
    header = struct.pack(">IIBBBBB", width, height, 8, COLOR_TYPE_BY_CHANNELS[channels], 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + png_chunk(b"IHDR", header)
        + png_chunk(b"IDAT", zlib.compress(bytes(scanlines)))
        + png_chunk(b"IEND", b"")
    )


def gradient_pixels(width: int, height: int, channels: int) -> bytes:
    return bytes(
        (x * 7 + y * 3 + channel * 11) % 256
        for y in range(height)
        for x in range(width)
        for channel in range(channels)
    )


def painted_pixels(painted: int, channels: int = RGBA_CHANNELS) -> bytes:
    background = bytes(BACKGROUND) + (b"\xff" if channels == RGBA_CHANNELS else b"")
    paint = bytes(PAINT) + (b"\xff" if channels == RGBA_CHANNELS else b"")
    return paint * painted + background * (CANVAS_PIXELS - painted)


def painted_png(painted: int, channels: int = RGBA_CHANNELS) -> bytes:
    return png_bytes(CANVAS_EDGE, CANVAS_EDGE, painted_pixels(painted, channels), channels)


def test_the_png_decoder_reverses_every_scanline_filter() -> None:
    width = 9
    height = 6
    for channels in (RGB_CHANNELS, RGBA_CHANNELS):
        pixels = gradient_pixels(width, height, channels)
        for filter_type in PNG_FILTER_TYPES:
            decoded = verify_web.decode_png(png_bytes(width, height, pixels, channels, filter_type))
            assert (decoded.width, decoded.height, decoded.channels) == (width, height, channels)
            assert decoded.pixels == pixels


def test_the_png_decoder_rejects_data_that_is_not_a_supported_png() -> None:
    for bad in (b"", b"not a png at all", png_bytes(2, 2, bytes(16))[:-20]):
        message: str | None = None
        try:
            verify_web.decode_png(bad)
        except ValueError as err:
            message = str(err)
        assert message is not None
        assert "PNG" in message


def test_a_blank_canvas_has_no_non_dominant_pixels_and_fails_the_pixel_contract() -> None:
    stats = verify_web.analyze_canvas_png(painted_png(0))
    assert stats.pixel_count == CANVAS_PIXELS
    assert stats.non_dominant_fraction == 0.0
    report = verify_web.build_report(ok_verdict(), "u", [])
    report.update(verify_web.canvas_fields(stats, ""))
    reason = verify_web.pixel_failure_reason(report)
    assert reason is not None
    assert "non-dominant" in reason


def test_a_painted_canvas_passes_the_pixel_contract_for_rgb_and_rgba() -> None:
    for channels in (RGB_CHANNELS, RGBA_CHANNELS):
        stats = verify_web.analyze_canvas_png(painted_png(PAINTED_ABOVE_THRESHOLD, channels))
        assert stats.non_dominant_fraction == PAINTED_ABOVE_THRESHOLD / CANVAS_PIXELS
        report = verify_web.build_report(ok_verdict(), "u", [])
        report.update(verify_web.canvas_fields(stats, ""))
        assert verify_web.pixel_failure_reason(report) is None


def test_the_pixel_threshold_is_half_a_percent_of_the_canvas() -> None:
    assert verify_web.MIN_NON_DOMINANT_FRACTION == PAINTED_AT_THRESHOLD / CANVAS_PIXELS
    below = verify_web.analyze_canvas_png(painted_png(PAINTED_BELOW_THRESHOLD))
    at = verify_web.analyze_canvas_png(painted_png(PAINTED_AT_THRESHOLD))
    report = verify_web.build_report(ok_verdict(), "u", [])
    report.update(verify_web.canvas_fields(below, ""))
    assert verify_web.pixel_failure_reason(report) is not None
    report.update(verify_web.canvas_fields(at, ""))
    assert verify_web.pixel_failure_reason(report) is None


def test_a_canvas_smaller_than_the_minimum_edge_fails_the_pixel_contract() -> None:
    pixels = bytes(PAINT) * TINY_CANVAS_EDGE * TINY_CANVAS_EDGE
    stats = verify_web.analyze_canvas_png(
        png_bytes(TINY_CANVAS_EDGE, TINY_CANVAS_EDGE, pixels, RGB_CHANNELS)
    )
    report = verify_web.build_report(ok_verdict(), "u", [])
    report.update(verify_web.canvas_fields(stats, ""))
    reason = verify_web.pixel_failure_reason(report)
    assert reason is not None
    assert str(TINY_CANVAS_EDGE) in reason


def test_a_report_without_canvas_analysis_fails_the_pixel_contract() -> None:
    report = verify_web.build_report(ok_verdict(), "u", [])
    reason = verify_web.pixel_failure_reason(report)
    assert reason is not None
    assert "canvas" in reason


def test_screenshot_analysis_reads_the_png_the_driver_wrote(tmp_path: Path) -> None:
    shot = tmp_path / "canvas.png"
    shot.write_bytes(painted_png(PAINTED_ABOVE_THRESHOLD))
    fields = verify_web.analyze_screenshot(shot)
    assert fields["canvas_pixel_count"] == CANVAS_PIXELS
    assert fields["canvas_analysis_error"] == ""
    missing = verify_web.analyze_screenshot(tmp_path / "absent.png")
    assert missing["canvas_pixel_count"] == 0
    assert "absent.png" in str(missing["canvas_analysis_error"])
    garbage = tmp_path / "garbage.png"
    garbage.write_bytes(b"garbage")
    assert verify_web.analyze_screenshot(garbage)["canvas_analysis_error"] != ""


def test_a_screenshot_decode_error_is_the_pixel_failure_reason(tmp_path: Path) -> None:
    garbage = tmp_path / "garbage.png"
    garbage.write_bytes(b"garbage")
    report = verify_web.build_report(ok_verdict(), "u", [])
    report.update(verify_web.analyze_screenshot(garbage))
    reason = verify_web.pixel_failure_reason(report)
    assert reason is not None
    assert str(report["canvas_analysis_error"]) in reason


def input_verdict(
    mode: str = "cdp-trusted",
    before: int = 0,
    down: int = KEY_DOWN_STATE,
    up: int = 0,
) -> dict[str, object]:
    verdict = ok_verdict()
    verdict["input_mode"] = mode
    verdict["key_state_before"] = before
    verdict["key_state_down"] = down
    verdict["key_state_up"] = up
    return verdict


def test_a_trusted_cdp_key_flip_is_real_input_and_passes_the_input_contract() -> None:
    report = verify_web.build_report(input_verdict(), "u", [])
    assert report["real_input_observed"] is True
    assert report["real_input_mode"] == "cdp-trusted"
    assert verify_web.input_failure_reason(report) is None


def test_a_key_state_that_never_flips_fails_the_input_contract() -> None:
    report = verify_web.build_report(input_verdict(down=0), "u", [])
    assert report["real_input_observed"] is False
    reason = verify_web.input_failure_reason(report)
    assert reason is not None
    assert "keyState" in reason


def test_a_key_state_that_stays_down_after_key_up_fails_the_input_contract() -> None:
    report = verify_web.build_report(input_verdict(up=KEY_DOWN_STATE), "u", [])
    assert report["real_input_observed"] is False
    assert verify_web.input_failure_reason(report) is not None


def test_a_key_state_that_starts_down_fails_the_input_contract() -> None:
    report = verify_web.build_report(input_verdict(before=KEY_DOWN_STATE), "u", [])
    assert verify_web.input_failure_reason(report) is not None


def test_an_untrusted_fallback_flip_is_recorded_but_is_not_real_input() -> None:
    report = verify_web.build_report(input_verdict(mode="synthetic-untrusted"), "u", [])
    assert report["real_input_observed"] is False
    assert report["real_input_mode"] == "synthetic-untrusted"
    reason = verify_web.input_failure_reason(report)
    assert reason is not None
    assert "untrusted" in reason


def test_a_report_without_input_observations_fails_the_input_contract() -> None:
    report = verify_web.build_report(ok_verdict(), "u", [])
    assert report["real_input_observed"] is False
    assert report["real_input_mode"] == "none"
    assert verify_web.input_failure_reason(report) is not None


def clock_report(first: object, second: object) -> dict[str, object]:
    verdict = ok_verdict()
    verdict["native_profiler_ms_first"] = first
    verdict["native_profiler_ms_second"] = second
    return verify_web.build_report(verdict, "u", [])


def test_an_advancing_native_profiler_clock_passes_the_clock_contract() -> None:
    report = clock_report(FIRST_PROFILER_MS, SECOND_PROFILER_MS)
    assert report["native_profiler_ms_first"] == FIRST_PROFILER_MS
    assert report["native_profiler_ms_second"] == SECOND_PROFILER_MS
    assert verify_web.clock_failure_reason(report) is None


def test_a_frozen_or_regressing_native_profiler_clock_fails_the_clock_contract() -> None:
    for first, second in (
        (FIRST_PROFILER_MS, FIRST_PROFILER_MS),
        (SECOND_PROFILER_MS, FIRST_PROFILER_MS),
        (0.0, 0.0),
        (-SECOND_PROFILER_MS, 0.0),
    ):
        reason = verify_web.clock_failure_reason(clock_report(first, second))
        assert reason is not None
        assert "nativeProfilerMs" in reason


def test_a_missing_native_profiler_clock_fails_the_clock_contract() -> None:
    for first, second in ((None, None), (FIRST_PROFILER_MS, None), ("fast", "faster")):
        reason = verify_web.clock_failure_reason(clock_report(first, second))
        assert reason is not None
        assert "nativeProfilerMs" in reason


def test_the_scene_contract_no_longer_reads_the_retired_input_state_facts() -> None:
    report = facts_report(managed_scene_facts())
    assert verify_web.scene_failure_reason(report) is None
    assert "inputStateBefore" not in managed_scene_facts()


def audio_verdict(ticks: list[tuple[int, float]] | None = None) -> dict[str, object]:
    measured = ticks if ticks is not None else [(index * 50, 0.4) for index in range(12)]
    return {
        "present": True,
        "oracle_installed": True,
        "constructor_found": True,
        "contexts": 1,
        "sample_rate": 48000,
        "state": "running",
        "errors": [],
        "total_ticks": len(measured),
        "ticks": [
            {
                "t": at,
                "peak": peak,
                "rms": peak / 2.0,
                "tone": 0.02 if peak > 0.0 else 0.0,
                "wrong_tone": 0.001 if peak > 0.0 else 0.0,
                "state": "running",
            }
            for at, peak in measured
        ],
        "window_start": 0,
        "window_end": 3000,
        "gesture": "cdp-trusted",
        "gesture_note": "",
    }


def healthy_lane_report(*, packaged: bool) -> dict[str, object]:
    verdict = input_verdict()
    verdict["native_profiler_ms_first"] = FIRST_PROFILER_MS
    verdict["native_profiler_ms_second"] = SECOND_PROFILER_MS
    verdict["console"] = [f"unitas-scene-facts {json.dumps(managed_scene_facts())}"]
    verdict["canvas_rect"] = dict(CANVAS_RECT)
    verdict["present_status"] = PRESENT_STATUS_OK
    verdict["pointer_observed"] = True
    verdict["pointer_mode"] = POINTER_MODE_TRUSTED
    verdict["pointer_x"] = 50.0
    verdict["pointer_y"] = 50.0
    verdict["audio"] = audio_verdict()
    verdict["bodyMotionFramesBefore"] = 0
    verdict["bodyMotionFramesAfter"] = 60
    verdict["dashMarkerSeen"] = True
    requests = [f"GET {COOKED_SCENE_PATH} -> {HTTP_OK} (4096 bytes)"] if packaged else []
    report = verify_web.build_report(
        verdict,
        "u",
        requests,
        packaged=verify_web.PackagedAppFacts(MODULE_BYTES, PUBLISH_SECONDS),
        served_headers=served_headers(),
    )
    stats = verify_web.analyze_canvas_png(painted_png(PAINTED_ABOVE_THRESHOLD))
    report.update(verify_web.canvas_fields(stats, ""))
    return report


def test_a_healthy_packaged_report_has_no_lane_failures() -> None:
    assert verify_web.lane_failures(healthy_lane_report(packaged=True), packaged=True) == []


def test_the_self_check_mode_skips_the_packaged_only_checks() -> None:
    report = healthy_lane_report(packaged=False)
    report["native_profiler_ms_second"] = report["native_profiler_ms_first"]
    report["console"] = []
    assert verify_web.lane_failures(report, packaged=False) == []
    labels = [label for label, _reason in verify_web.lane_failures(report, packaged=True)]
    assert "web-clock" in labels
    assert "web-scene" in labels


def test_the_self_check_mode_still_enforces_pixels_and_real_input() -> None:
    report = healthy_lane_report(packaged=False)
    report.update(verify_web.canvas_fields(verify_web.analyze_canvas_png(painted_png(0)), ""))
    report["real_input_observed"] = False
    labels = [label for label, _reason in verify_web.lane_failures(report, packaged=False)]
    assert labels == ["web-pixels", "web-input"]


def test_lane_failures_are_folded_into_the_report_ok_and_reason() -> None:
    report = healthy_lane_report(packaged=True)
    report["native_profiler_ms_second"] = report["native_profiler_ms_first"]
    failures = verify_web.lane_failures(report, packaged=True)
    verify_web.fold_failures(report, failures)
    assert report["ok"] is False
    assert "nativeProfilerMs" in str(report["reason"])
    healthy = healthy_lane_report(packaged=True)
    verify_web.fold_failures(healthy, [])
    assert healthy["ok"] is True
    assert healthy["reason"] == ""


def test_the_driver_failure_stays_in_the_folded_reason() -> None:
    report = healthy_lane_report(packaged=True)
    report["ok"] = False
    report["reason"] = "the web player never reported a boot within 30s"
    verify_web.fold_failures(report, verify_web.lane_failures(report, packaged=True))
    assert report["ok"] is False
    assert "never reported a boot" in str(report["reason"])


def test_the_self_check_page_paints_a_canvas_and_publishes_the_key_state() -> None:
    html = verify_web.SELF_CHECK_HTML
    assert 'id="unitas-canvas"' in html
    assert "keydown" in html
    assert "keyup" in html
    assert "keyState" in html


def test_the_self_check_page_publishes_the_present_status_and_the_pointer() -> None:
    html = verify_web.SELF_CHECK_HTML
    assert "presentStatus" in html
    assert "pointermove" in html
    assert "lastPointer" in html


def test_a_canvas_rect_a_zero_present_status_and_an_observed_pointer_pass_their_contracts() -> None:
    report = healthy_lane_report(packaged=True)
    assert verify_web.canvas_rect_failure_reason(report) is None
    assert verify_web.present_failure_reason(report) is None
    assert verify_web.pointer_failure_reason(report) is None


def test_a_packaged_report_without_a_canvas_rect_fails_the_canvas_rect_contract() -> None:
    report = healthy_lane_report(packaged=True)
    report["canvas_rect"] = None
    reason = verify_web.canvas_rect_failure_reason(report)
    assert reason is not None
    assert "canvas rect" in reason
    labels = [label for label, _reason in verify_web.lane_failures(report, packaged=True)]
    assert labels == ["web-canvas-rect"]


def test_a_packaged_report_with_a_zero_area_canvas_rect_fails_the_canvas_rect_contract() -> None:
    report = healthy_lane_report(packaged=True)
    report["canvas_rect"] = {**CANVAS_RECT, "width": 0.0}
    reason = verify_web.canvas_rect_failure_reason(report)
    assert reason is not None
    assert "positive width and height" in reason
    labels = [label for label, _reason in verify_web.lane_failures(report, packaged=True)]
    assert labels == ["web-canvas-rect"]


def test_a_packaged_report_without_a_present_status_fails_the_present_contract() -> None:
    report = healthy_lane_report(packaged=True)
    report["present_status"] = None
    reason = verify_web.present_failure_reason(report)
    assert reason is not None
    assert "presentStatus" in reason
    labels = [label for label, _reason in verify_web.lane_failures(report, packaged=True)]
    assert labels == ["web-present"]


def test_a_packaged_report_with_a_nonzero_present_status_fails_the_present_contract() -> None:
    report = healthy_lane_report(packaged=True)
    report["present_status"] = -3
    reason = verify_web.present_failure_reason(report)
    assert reason is not None
    assert "presentStatus=-3" in reason
    labels = [label for label, _reason in verify_web.lane_failures(report, packaged=True)]
    assert labels == ["web-present"]


def test_a_packaged_report_without_an_observed_pointer_fails_the_pointer_contract() -> None:
    report = healthy_lane_report(packaged=True)
    report["pointer_observed"] = False
    reason = verify_web.pointer_failure_reason(report)
    assert reason is not None
    assert "pointer" in reason
    labels = [label for label, _reason in verify_web.lane_failures(report, packaged=True)]
    assert labels == ["web-pointer"]


def test_the_self_check_mode_skips_the_canvas_rect_the_present_and_the_pointer_checks() -> None:
    report = healthy_lane_report(packaged=False)
    report["canvas_rect"] = None
    report["present_status"] = None
    report["pointer_observed"] = False
    assert verify_web.lane_failures(report, packaged=False) == []


def test_a_measured_audio_output_passes_the_audio_contract() -> None:
    report = healthy_lane_report(packaged=True)
    assert verify_web.audio_failure_reason(report) is None
    labels = [label for label, _reason in verify_web.lane_failures(report, packaged=True)]
    assert "web-audio" not in labels


def test_a_wrong_tone_in_the_measured_output_fails_the_audio_contract() -> None:
    report = healthy_lane_report(packaged=True)
    audio = report["audio"]
    assert isinstance(audio, dict)
    ticks = audio.get("ticks")
    assert isinstance(ticks, list)
    for tick in ticks:
        assert isinstance(tick, dict)
        tick["tone"] = 0.01
        tick["wrong_tone"] = 0.4
    reason = verify_web.audio_failure_reason(report)
    assert reason is not None
    assert "wrong tone" in reason


def test_too_few_energy_ticks_fail_the_audio_contract() -> None:
    report = healthy_lane_report(packaged=True)
    report["audio"] = audio_verdict([(index * 50, 0.4) for index in range(4)])
    reason = verify_web.audio_failure_reason(report)
    assert reason is not None
    assert "energy tick(s)" in reason


def test_a_silent_start_fails_the_audio_contract() -> None:
    report = healthy_lane_report(packaged=True)
    ticks = [(index * 50, 0.4) for index in range(12)]
    ticks[0] = (0, 0.0)
    report["audio"] = audio_verdict(ticks)
    reason = verify_web.audio_failure_reason(report)
    assert reason is not None
    assert "began with silence" in reason


def test_a_silent_end_fails_the_audio_contract() -> None:
    report = healthy_lane_report(packaged=True)
    ticks = [(index * 50, 0.4) for index in range(12)]
    ticks[-1] = ((len(ticks) - 1) * 50, 0.0)
    report["audio"] = audio_verdict(ticks)
    reason = verify_web.audio_failure_reason(report)
    assert reason is not None
    assert "ended with silence" in reason


def test_a_window_without_tone_identity_samples_fails_the_audio_contract() -> None:
    report = healthy_lane_report(packaged=True)
    audio = report["audio"]
    assert isinstance(audio, dict)
    ticks = audio.get("ticks")
    assert isinstance(ticks, list)
    for tick in ticks:
        assert isinstance(tick, dict)
        tick.pop("tone")
        tick.pop("wrong_tone")
    reason = verify_web.audio_failure_reason(report)
    assert reason is not None
    assert "tone-identity" in reason


def test_a_tone_below_the_floor_fails_the_audio_contract() -> None:
    report = healthy_lane_report(packaged=True)
    audio = report["audio"]
    assert isinstance(audio, dict)
    ticks = audio.get("ticks")
    assert isinstance(ticks, list)
    for tick in ticks:
        assert isinstance(tick, dict)
        tick["tone"] = 0.0
        tick["wrong_tone"] = 0.0
    reason = verify_web.audio_failure_reason(report)
    assert reason is not None
    assert "tone floor" in reason


def test_a_window_that_is_mostly_silent_fails_the_audio_contract() -> None:
    report = healthy_lane_report(packaged=True)
    ticks = [(index * 50, 0.4) for index in range(12)]
    for index in (2, 3, 8, 9):
        ticks[index] = (index * 50, 0.0)
    report["audio"] = audio_verdict(ticks)
    reason = verify_web.audio_failure_reason(report)
    assert reason is not None
    assert "carried audible energy" in reason


def test_a_silent_engine_fails_the_audio_contract() -> None:
    report = healthy_lane_report(packaged=True)
    report["audio"] = audio_verdict([(index * 50, 0.0) for index in range(12)])
    reason = verify_web.audio_failure_reason(report)
    assert reason is not None
    assert "energy floor" in reason
    labels = [label for label, _reason in verify_web.lane_failures(report, packaged=True)]
    assert labels == ["web-audio"]


def test_a_page_without_an_audio_context_fails_the_audio_contract() -> None:
    report = healthy_lane_report(packaged=True)
    audio = report["audio"]
    assert isinstance(audio, dict)
    audio["contexts"] = 0
    reason = verify_web.audio_failure_reason(report)
    assert reason is not None
    assert "no AudioContext" in reason


def test_a_report_carrying_the_wrong_tone_fails_the_audio_contract() -> None:
    report = healthy_lane_report(packaged=True)
    audio = report["audio"]
    assert isinstance(audio, dict)
    ticks = audio["ticks"]
    assert isinstance(ticks, list)
    for tick in ticks:
        assert isinstance(tick, dict)
        tick["tone"] = 0.001
        tick["wrong_tone"] = 0.01
    reason = verify_web.audio_failure_reason(report)
    assert reason is not None
    assert "wrong tone" in reason


def test_a_page_without_the_audio_oracle_fails_the_audio_contract() -> None:
    report = healthy_lane_report(packaged=True)
    audio = report["audio"]
    assert isinstance(audio, dict)
    audio["present"] = False
    reason = verify_web.audio_failure_reason(report)
    assert reason is not None
    assert "no audio oracle" in reason


def test_a_long_silent_window_in_the_measured_output_fails_the_audio_contract() -> None:
    report = healthy_lane_report(packaged=True)
    ticks = [
        (0, 0.4),
        (50, 0.4),
        (100, 0.4),
        (900, 0.4),
        (950, 0.4),
        (1000, 0.4),
        (1050, 0.4),
        (1100, 0.4),
        (1150, 0.4),
        (1200, 0.4),
        (1250, 0.4),
        (1300, 0.4),
    ]
    report["audio"] = audio_verdict(ticks)
    reason = verify_web.audio_failure_reason(report)
    assert reason is not None
    assert "fell silent" in reason


def test_the_self_check_mode_skips_the_audio_contract() -> None:
    report = healthy_lane_report(packaged=False)
    report["audio"] = audio_verdict([(index * 50, 0.0) for index in range(12)])
    assert verify_web.lane_failures(report, packaged=False) == []


def test_the_pixel_oracle_analyses_the_canvas_region_capture(tmp_path: Path) -> None:
    shot = tmp_path / "canvas.png"
    shot.write_bytes(painted_png(PAINTED_ABOVE_THRESHOLD))
    verdict = ok_verdict()
    verdict["screenshot"] = str(shot)
    verdict["canvas_rect"] = dict(CANVAS_RECT)
    fields = verify_web.analyze_verdict_screenshot(verdict)
    assert fields["canvas_analysis_error"] == ""
    assert fields["canvas_pixel_count"] == CANVAS_PIXELS


def test_the_pixel_oracle_fails_closed_without_a_canvas_rect(tmp_path: Path) -> None:
    shot = tmp_path / "canvas.png"
    shot.write_bytes(painted_png(PAINTED_ABOVE_THRESHOLD))
    verdict = ok_verdict()
    verdict["screenshot"] = str(shot)
    verdict["canvas_rect"] = None
    fields = verify_web.analyze_verdict_screenshot(verdict)
    assert fields["canvas_analysis_error"] == verify_web.NO_CANVAS_REGION
    report = verify_web.build_report(verdict, "u", [])
    report.update(fields)
    reason = verify_web.pixel_failure_reason(report)
    assert reason is not None
    assert "canvas rect" in reason


def test_the_pixel_oracle_rejects_a_capture_that_is_not_the_canvas_region(tmp_path: Path) -> None:
    shot = tmp_path / "canvas.png"
    shot.write_bytes(painted_png(PAINTED_ABOVE_THRESHOLD))
    verdict = ok_verdict()
    verdict["screenshot"] = str(shot)
    verdict["canvas_rect"] = {**CANVAS_RECT, "width": 640.0, "height": 360.0}
    fields = verify_web.analyze_verdict_screenshot(verdict)
    assert fields["canvas_analysis_error"] != ""
    assert "not the canvas" in str(fields["canvas_analysis_error"])


def test_the_lane_report_declares_the_oracle_fields() -> None:
    for field in (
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
        "native_profiler_ms_first",
        "native_profiler_ms_second",
    ):
        assert field in verify_web.REPORT_FIELDS


def test_the_lane_report_declares_the_mouse_the_prefs_and_the_served_header_fields() -> None:
    for field in ("mouse_buttons", "mouse_button_summary", "prefs_persistence", "served_headers"):
        assert field in verify_web.REPORT_FIELDS
    report = verify_web.build_report(ok_verdict(), "u", [], served_headers=served_headers())
    assert report["mouse_button_summary"] == (
        "left press=1 release=0, middle press=1 release=0, right press=1 release=0"
    )
    assert report["served_headers"] == served_headers()
    prefs = report["prefs_persistence"]
    assert isinstance(prefs, dict)
    assert prefs["key"] == PREFS_KEY


def test_a_complete_report_passes_the_served_header_mouse_and_prefs_checks() -> None:
    report = healthy_lane_report(packaged=True)
    assert verify_web.served_headers_failure_reason(report) is None
    assert verify_web.mouse_button_failure_reason(report) is None
    assert verify_web.prefs_persistence_failure_reason(report) is None


def test_an_index_page_without_the_opener_policy_fails_the_served_header_check() -> None:
    report = healthy_lane_report(packaged=True)
    report["served_headers"] = {
        "index": {"cross_origin_embedder_policy": "require-corp"},
        "wasm": {"path": "_framework/dotnet.native.wasm", "content_type": "application/wasm"},
        "js": {"path": "_framework/dotnet.js", "cache_control": "no-store"},
    }
    reason = verify_web.served_headers_failure_reason(report)
    assert reason is not None
    assert "Cross-Origin-Opener-Policy" in reason
    labels = [label for label, _reason in verify_web.lane_failures(report, packaged=True)]
    assert labels == ["web-served-headers"]


def test_an_index_page_without_the_embedder_policy_fails_the_served_header_check() -> None:
    report = healthy_lane_report(packaged=True)
    report["served_headers"] = {
        "index": {"cross_origin_opener_policy": "same-origin"},
        "wasm": {"path": "_framework/dotnet.native.wasm", "content_type": "application/wasm"},
        "js": {"path": "_framework/dotnet.js", "cache_control": "no-store"},
    }
    reason = verify_web.served_headers_failure_reason(report)
    assert reason is not None
    assert "Cross-Origin-Embedder-Policy" in reason


def test_a_wasm_module_served_with_the_wrong_content_type_fails_the_served_header_check() -> None:
    report = healthy_lane_report(packaged=True)
    report["served_headers"] = {
        "index": {
            "cross_origin_opener_policy": "same-origin",
            "cross_origin_embedder_policy": "require-corp",
        },
        "wasm": {
            "path": "_framework/dotnet.native.wasm",
            "content_type": "application/octet-stream",
        },
        "js": {"path": "_framework/dotnet.js", "cache_control": "no-store"},
    }
    reason = verify_web.served_headers_failure_reason(report)
    assert reason is not None
    assert "application/wasm" in reason


def test_a_script_served_without_the_no_store_cache_control_fails_the_served_header_check() -> None:
    report = healthy_lane_report(packaged=True)
    report["served_headers"] = {
        "index": {
            "cross_origin_opener_policy": "same-origin",
            "cross_origin_embedder_policy": "require-corp",
        },
        "wasm": {"path": "_framework/dotnet.native.wasm", "content_type": "application/wasm"},
        "js": {"path": "_framework/dotnet.js", "cache_control": "max-age=31536000"},
    }
    reason = verify_web.served_headers_failure_reason(report)
    assert reason is not None
    assert "no-store" in reason


def mouse_button_entry(report: dict[str, object], name: str) -> dict[str, object]:
    buttons = report["mouse_buttons"]
    assert isinstance(buttons, list)
    entries = [entry for entry in buttons if isinstance(entry, dict)]
    matching = [entry for entry in entries if entry.get("button") == name]
    assert matching
    return matching[0]


def test_a_mouse_button_that_never_pressed_fails_the_mouse_button_check() -> None:
    report = healthy_lane_report(packaged=True)
    mouse_button_entry(report, "middle")["pressed"] = False
    reason = verify_web.mouse_button_failure_reason(report)
    assert reason is not None
    assert "middle" in reason
    labels = [label for label, _reason in verify_web.lane_failures(report, packaged=True)]
    assert labels == ["web-mouse-buttons"]


def test_a_mouse_button_that_never_released_fails_the_mouse_button_check() -> None:
    report = healthy_lane_report(packaged=True)
    mouse_button_entry(report, "right")["released"] = False
    reason = verify_web.mouse_button_failure_reason(report)
    assert reason is not None
    assert "right" in reason


def test_a_mouse_button_seen_only_through_the_untrusted_fallback_fails_the_check() -> None:
    report = healthy_lane_report(packaged=True)
    mouse_button_entry(report, "left")["mode"] = MOUSE_MODE_UNTRUSTED
    reason = verify_web.mouse_button_failure_reason(report)
    assert reason is not None
    assert MOUSE_MODE_UNTRUSTED in reason


def test_a_missing_mouse_button_fails_the_mouse_button_check() -> None:
    report = healthy_lane_report(packaged=True)
    buttons = report["mouse_buttons"]
    assert isinstance(buttons, list)
    report["mouse_buttons"] = [
        entry for entry in buttons if isinstance(entry, dict) and entry.get("button") != "middle"
    ]
    reason = verify_web.mouse_button_failure_reason(report)
    assert reason is not None
    assert "middle" in reason


def test_a_preference_that_reads_back_differently_after_the_reload_fails_the_check() -> None:
    report = healthy_lane_report(packaged=True)
    prefs = report["prefs_persistence"]
    assert isinstance(prefs, dict)
    prefs["read_after_reload"] = '{"quality":"low"}'
    reason = verify_web.prefs_persistence_failure_reason(report)
    assert reason is not None
    assert "read back" in reason
    labels = [label for label, _reason in verify_web.lane_failures(report, packaged=True)]
    assert labels == ["web-prefs-persistence"]


def test_a_preference_that_is_never_loaded_after_the_reload_fails_the_check() -> None:
    report = healthy_lane_report(packaged=True)
    prefs = report["prefs_persistence"]
    assert isinstance(prefs, dict)
    prefs["prefs_loaded"] = False
    reason = verify_web.prefs_persistence_failure_reason(report)
    assert reason is not None
    assert "preferences as loaded" in reason


def test_a_preference_that_is_never_written_fails_the_prefs_check() -> None:
    report = healthy_lane_report(packaged=True)
    prefs = report["prefs_persistence"]
    assert isinstance(prefs, dict)
    prefs["write_status"] = 1
    reason = verify_web.prefs_persistence_failure_reason(report)
    assert reason is not None
    assert "requires 0" in reason


def test_the_self_check_mode_skips_the_served_header_mouse_and_prefs_checks() -> None:
    report = healthy_lane_report(packaged=False)
    report["served_headers"] = {}
    report["mouse_buttons"] = []
    report["prefs_persistence"] = {}
    assert verify_web.lane_failures(report, packaged=False) == []
    labels = [label for label, _reason in verify_web.lane_failures(report, packaged=True)]
    assert "web-served-headers" in labels
    assert "web-mouse-buttons" in labels
    assert "web-prefs-persistence" in labels


def test_every_native_callback_target_is_marked_unmanaged_callers_only() -> None:
    path = verify_web.REPO_ROOT / "bridge" / "Unitas.PlayerHost.Web" / "Host.cs"
    lines = path.read_text(encoding="utf-8").splitlines()
    targets: list[str] = []
    for line in lines:
        stripped = line.strip()
        if "&On" not in stripped:
            continue
        targets.append(stripped.split("&", 1)[1].rstrip(",);"))
    assert len(targets) == WEB_HOST_CALLBACK_COUNT
    for target in targets:
        declaration = None
        for index, line in enumerate(lines):
            if f" {target}(" in line and "private static" in line:
                declaration = index
                break
        assert declaration is not None, target
        marker_index = declaration - 1
        while marker_index >= 0 and not lines[marker_index].strip():
            marker_index -= 1
        assert lines[marker_index].strip().startswith("[UnmanagedCallersOnly"), target


def test_input_gameplay_passes_when_body_motion_frames_advance_and_dash_marker_seen() -> None:
    report = healthy_lane_report(packaged=True)
    assert verify_web.input_gameplay_failure_reason(report) is None
    assert verify_web.lane_failures(report, packaged=True) == []


def test_input_gameplay_fails_when_the_body_motion_frames_were_not_observed() -> None:
    report = healthy_lane_report(packaged=True)
    report["bodyMotionFramesBefore"] = None
    reason = verify_web.input_gameplay_failure_reason(report)
    assert reason is not None
    assert "bodyMotionFrames" in reason
    labels = [label for label, _ in verify_web.lane_failures(report, packaged=True)]
    assert "web-input-gameplay" in labels


def test_input_gameplay_fails_when_body_motion_frames_do_not_advance() -> None:
    report = healthy_lane_report(packaged=True)
    report["bodyMotionFramesBefore"] = 10.0
    report["bodyMotionFramesAfter"] = 10.0
    reason = verify_web.input_gameplay_failure_reason(report)
    assert reason is not None
    assert "bodyMotionFrames" in reason
    labels = [label for label, _ in verify_web.lane_failures(report, packaged=True)]
    assert "web-input-gameplay" in labels


def test_input_gameplay_fails_when_dash_marker_is_not_seen() -> None:
    report = healthy_lane_report(packaged=True)
    report["dashMarkerSeen"] = False
    reason = verify_web.input_gameplay_failure_reason(report)
    assert reason is not None
    assert "dashMarkerSeen" in reason
    labels = [label for label, _ in verify_web.lane_failures(report, packaged=True)]
    assert "web-input-gameplay" in labels


WEB_LANE_URL = "http://127.0.0.1:8000/index.html"
WEB_DEVICE_REPORT_FIELDS = (
    "gamepad_connected",
    "gamepad_button_observed",
    "app_focus_before",
    "app_focus_after",
    "focus_delivered_count",
)
FOCUS_DELIVERED_COUNT = 2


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
        "focus_delivered_count": FOCUS_DELIVERED_COUNT,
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
    assert report["focus_delivered_count"] == FOCUS_DELIVERED_COUNT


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
