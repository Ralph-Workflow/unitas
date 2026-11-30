from __future__ import annotations

import contextlib
import io
import json
import urllib.request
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
    }


def facts_report(facts: dict[str, object]) -> dict[str, object]:
    verdict = ok_verdict()
    verdict["console"] = [f"unitas-scene-facts {json.dumps(facts)}"]
    return verify_web.build_report(
        verdict,
        "http://127.0.0.1:8000/index.html",
        [],
        module_bytes=MODULE_BYTES,
        publish_seconds=PUBLISH_SECONDS,
    )


def managed_scene_facts() -> dict[str, object]:
    return {
        "sceneObjectCount": NATIVE_SCENE_OBJECT_COUNT,
        "sceneReady": 1,
        "inputStateBefore": 0.0,
        "inputStateAfter": 1.0,
        "managedBoot": MANAGED_BOOT,
        "managedSceneObjectCount": MANAGED_SCENE_OBJECT_COUNT,
    }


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
        module_bytes=MODULE_BYTES,
        publish_seconds=PUBLISH_SECONDS,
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


def test_a_lane_report_without_a_packaged_module_size_fails_the_packaged_contract() -> None:
    report = verify_web.build_report(ok_verdict(), "u", [])
    reason = verify_web.packaged_failure_reason(report)
    assert reason is not None
    assert "module_bytes" in reason


def test_a_lane_report_without_a_boot_time_fails_the_packaged_contract() -> None:
    report = verify_web.build_report(ok_verdict(), "u", [], module_bytes=MODULE_BYTES)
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
    report = verify_web.build_report(ok_verdict(), "u", [], publish_seconds=PUBLISH_SECONDS)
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

    def record_run_step(label: str, command: tuple[str, ...], budget: float) -> tuple[int, str]:
        del label, budget
        commands.append(tuple(command))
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
