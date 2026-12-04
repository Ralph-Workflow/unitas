from __future__ import annotations

import ast
import contextlib
import importlib.util
import io
import json
import math
import os
import re
import shutil
import struct
import subprocess
import tempfile
import threading
import time
import wave
from itertools import combinations, product
from pathlib import Path
from typing import TYPE_CHECKING
from unittest import mock

from tools import (
    sample_manifest,
    verify,
    verify_device,
    verify_holding,
    verify_perf,
    verify_rust_cache,
    verify_samples,
    verify_timed,
    verify_web,
)

if TYPE_CHECKING:
    from collections.abc import Callable

HOLD_SECONDS = 0.6
MEASURED_VALUE = 1.0
HOST_CONTENTION_SHARE = 0.5
_SCORE_FROM_ASSERTION = 7
MEASURED_CEILING = 8.4


def test_every_registered_gate_has_a_make_leg() -> None:
    makefile = (verify.REPO_ROOT / "Makefile").read_text(encoding="utf-8")
    for name in sorted(verify.GATES):
        assert f"tools/verify.py {name}" in makefile, f"{name} has no Makefile leg"


def test_pytest_command_matches_the_xdist_availability() -> None:
    command = verify.pytest_command()
    assert command[1:4] == ["-m", "pytest", "-q"]
    available = importlib.util.find_spec("xdist") is not None
    assert ("-n" in command) == available
    if available:
        assert command[command.index("-n") + 1] == str(verify.PYTEST_WORKERS)


def test_rust_test_package_concurrency_covers_the_heaviest_package() -> None:
    assert verify.RUST_TEST_PACKAGE_CONCURRENCY >= verify.RUST_TEST_HEAVIEST_PACKAGE_BINARIES
    assert verify.RUST_TEST_PACKAGE_CONCURRENCY <= verify.RUST_TEST_CONCURRENCY


def test_secret_scan_excludes_library_build_output_but_not_sources() -> None:
    assert any(
        re.search(pattern, "samples/marble-rush/Library/UnitasScriptAssemblies/Assembly-CSharp.dll")
        for pattern in verify.SECRET_SCAN_EXCLUDES
    )


def test_heavy_rust_packages_cap_concurrent_binaries_below_the_default() -> None:
    assert verify.RUST_TEST_HEAVY_PACKAGE_CONCURRENCY < verify.RUST_TEST_PACKAGE_CONCURRENCY
    assert len(verify.RUST_TEST_HEAVY_PACKAGES) <= verify.RUST_TEST_HEAVY_GLOBAL_CONCURRENCY
    assert verify.RUST_TEST_HEAVY_PACKAGE_CONCURRENCY >= 1
    for package in verify.RUST_TEST_HEAVY_PACKAGES:
        assert package.startswith("unitas-")


def test_cargo_test_uses_dedicated_target_dir() -> None:
    key = verify.worktree_cache_key()
    assert Path.home() / ".cache" / "unitas" / f"test-rs-{key}" == verify.CARGO_TEST_TARGET_DIR
    assert verify.CARGO_TEST_TARGET_DIR == verify.RUST_TEST_TARGET_DIR
    stage = Path.home() / ".cache" / "unitas" / f"rust-test-stage-{key}"
    assert verify.rust_test_stage_dir() == stage
    makefile = (verify.REPO_ROOT / "Makefile").read_text(encoding="utf-8")
    assert "cargo-test-compile" in makefile
    assert "verify.py cargo-test-compile" in makefile


def test_rust_test_target_dir_is_keyed_per_worktree(tmp_path: Path) -> None:
    other = tmp_path / "other-worktree"
    other.mkdir()
    first = verify.rust_test_cache_dir(verify.REPO_ROOT)
    second = verify.rust_test_cache_dir(other)
    assert first != second
    assert first.parent == verify.GATE_CACHE_ROOT
    assert second.parent == verify.GATE_CACHE_ROOT
    assert first.name == f"test-rs-{verify.worktree_cache_key(verify.REPO_ROOT)}"
    assert second.name == f"test-rs-{verify.worktree_cache_key(other)}"
    assert len(verify.worktree_cache_key(other)) == verify.WORKTREE_CACHE_KEY_LEN
    assert verify.rust_test_stage_cache_dir(other).name == (
        f"rust-test-stage-{verify.worktree_cache_key(other)}"
    )


def test_load_rust_test_binaries_manifest_rejects_foreign_package_dirs(
    tmp_path: Path,
) -> None:
    foreign_root = Path(tempfile.mkdtemp(prefix="unitas-foreign-", dir=verify.REPO_ROOT.parent))
    try:
        foreign_package = foreign_root / "other-worktree" / "crates" / "unitas-runtime"
        foreign_package.mkdir(parents=True)
        executable = tmp_path / "scene_navigation_terrain_registration"
        executable.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        executable.chmod(0o755)
        local_package = verify.REPO_ROOT / "crates" / "unitas-runtime"
        payload = [
            {
                "name": "foreign",
                "executable": str(executable),
                "package_dir": str(foreign_package),
            },
            {
                "name": "local",
                "executable": str(executable),
                "package_dir": str(local_package),
            },
        ]
        manifest = tmp_path / "unitas-rust-test-binaries.json"
        manifest.write_text(json.dumps(payload), encoding="utf-8")
        with mock.patch.object(verify, "rust_test_binaries_manifest_path", return_value=manifest):
            loaded = verify.load_rust_test_binaries_manifest()
        assert loaded == [("local", str(executable), str(local_package))]
    finally:
        shutil.rmtree(foreign_root, ignore_errors=True)


def test_pytest_gate_runs_with_a_worktree_private_temp_root() -> None:
    environment = verify.pytest_environment()
    temp_root = Path(environment["TMPDIR"])
    assert temp_root == verify.REPO_ROOT / "target" / "pytest-tmp"
    assert temp_root.is_dir()
    assert verify.REPO_ROOT in temp_root.parents


def test_replace_stale_runtime_cdylib_from_deps_prefers_newer_deps(tmp_path: Path) -> None:
    profile = tmp_path / "debug"
    deps = profile / "deps"
    deps.mkdir(parents=True)
    name = "libunitas_runtime.dylib"
    top = profile / name
    deps_lib = deps / name
    top.write_bytes(b"stale")
    deps_lib.write_bytes(b"fresh-from-deps")
    older = time.time() - 60
    newer = time.time()
    os.utime(top, (older, older))
    os.utime(deps_lib, (newer, newer))
    assert verify.replace_stale_runtime_cdylib_from_deps(tmp_path) is True
    assert top.read_bytes() == b"fresh-from-deps"


def test_cargo_test_compile_writes_a_reuse_manifest(tmp_path: Path) -> None:
    package = verify.REPO_ROOT / "crates" / "unitas-core"
    binary = tmp_path / "fake_test"
    binary.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
    binary.chmod(0o755)
    binaries = [("fake", str(binary), str(package))]
    stage = tmp_path / "stage"

    def fake_compile() -> tuple[int, list[tuple[str, str, str]]]:
        return 0, binaries

    with (
        mock.patch.object(verify, "RUST_TEST_TARGET_DIR", tmp_path),
        mock.patch.object(verify, "rust_test_stage_dir", return_value=stage),
        mock.patch.object(verify, "cargo_test_binaries", side_effect=fake_compile),
        mock.patch.object(verify, "refresh_runtime_cdylib", return_value=0),
        contextlib.redirect_stdout(io.StringIO()),
    ):
        code = verify.run_cargo_test_compile()
        loaded = verify.load_rust_test_binaries_manifest()
    assert code == 0
    assert loaded is not None
    assert len(loaded) == 1
    name, executable, package_dir = loaded[0]
    assert name == "fake"
    assert package_dir == str(package)
    assert Path(executable).parent == stage
    assert Path(executable).is_file()


def test_rust_test_binaries_are_staged_on_local_storage(tmp_path: Path) -> None:
    package = tmp_path / "pkg"
    package.mkdir()
    binary = tmp_path / "fake_test"
    binary.write_text("a", encoding="utf-8")
    binary.chmod(0o755)
    stage = tmp_path / "stage"
    with mock.patch.object(verify, "rust_test_stage_dir", return_value=stage):
        staged = verify.stage_rust_test_binaries([("fake", str(binary), str(package))])
    assert len(staged) == 1
    name, executable, package_dir = staged[0]
    assert name == "fake"
    assert package_dir == str(package)
    assert Path(executable).parent == stage
    assert Path(executable).read_text(encoding="utf-8") == "a"
    binary.write_text("bb", encoding="utf-8")
    with mock.patch.object(verify, "rust_test_stage_dir", return_value=stage):
        staged = verify.stage_rust_test_binaries([("fake", str(binary), str(package))])
    assert Path(staged[0][1]).read_text(encoding="utf-8") == "bb"


def test_cargo_test_reuses_compile_manifest_without_recompiling(tmp_path: Path) -> None:
    package = verify.REPO_ROOT / "crates" / "unitas-core"
    binary = tmp_path / "fake_test"
    binary.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
    binary.chmod(0o755)
    binaries = [("fake", str(binary), str(package))]

    def boom() -> tuple[int, list[tuple[str, str, str]]]:
        message = "cargo must not recompile when the manifest is reusable"
        raise AssertionError(message)

    with mock.patch.object(verify, "RUST_TEST_TARGET_DIR", tmp_path):
        verify.write_rust_test_binaries_manifest(binaries)
        with (
            mock.patch.object(verify, "cargo_test_binaries", side_effect=boom),
            mock.patch.object(
                verify,
                "run_test_binaries",
                return_value=[("fake", 0, 0.01, "")],
            ),
            contextlib.redirect_stdout(io.StringIO()),
        ):
            code = verify.run_cargo_test()
    assert code == 0


def test_cargo_test_interleaves_heavy_and_light_packages(tmp_path: Path) -> None:
    pkg_fast = tmp_path / "crates" / "unitas-core"
    pkg_heavy_build = tmp_path / "crates" / "unitas-build"
    pkg_heavy_runtime = tmp_path / "crates" / "unitas-runtime"
    for pkg in (pkg_fast, pkg_heavy_build, pkg_heavy_runtime):
        pkg.mkdir(parents=True)
    binaries = [
        ("build_a", "/bin/build_a", str(pkg_heavy_build)),
        ("build_b", "/bin/build_b", str(pkg_heavy_build)),
        ("runtime_a", "/bin/runtime_a", str(pkg_heavy_runtime)),
        ("light_a", "/bin/light_a", str(pkg_fast)),
        ("light_b", "/bin/light_b", str(pkg_fast)),
    ]
    ordered = [name for name, _exe, _pkg in verify.order_test_binaries(binaries)]
    assert ordered.index("light_a") < ordered.index("build_b"), ordered
    assert ordered[:3] == ["build_a", "runtime_a", "light_a"], ordered


class FakeClock:
    def __init__(self, now: float) -> None:
        self.now = now

    def __call__(self) -> float:
        return self.now


def holding_shim(order: Path) -> verify_holding.SubprocessShim:
    return verify_holding.SubprocessShim(verify_holding.holding_popen(HOLD_SECONDS, order))


def record_in_flight_spans(
    run: Callable[[], list[tuple[str, int, float, str]]],
) -> tuple[list[tuple[str, int, float, str]], list[tuple[float, float]]]:
    original = verify.run_one_test_binary
    spans: list[tuple[float, float]] = []

    def recording(
        item: verify.RustTestTask,
        window: verify.ContentionWindow | None = verify.NO_LIVE_WINDOW,
    ) -> tuple[str, int, float, str]:
        started = time.monotonic()
        result = original(item, window)
        spans.append((started, time.monotonic()))
        return result

    with mock.patch.object(verify, "run_one_test_binary", recording):
        results = run()
    return results, spans


def test_rust_test_binaries_of_one_package_are_not_serialized(tmp_path: Path) -> None:
    package = tmp_path / "pkg"
    package.mkdir()
    order = tmp_path / "order.txt"
    order.touch()
    count = min(
        verify.RUST_TEST_CONCURRENCY,
        verify.RUST_TEST_PACKAGE_CONCURRENCY,
        verify.RUST_TEST_HEAVIEST_PACKAGE_BINARIES,
    )
    binaries = [(f"fake{index}", "/holding", str(package)) for index in range(count)]
    with (
        mock.patch.object(verify, "subprocess", holding_shim(order)),
        mock.patch.object(verify, "kill_timed_gate_group"),
        mock.patch.object(verify, "RUST_TEST_BINARY_TIMEOUT_SECONDS", 600),
    ):
        results, spans = record_in_flight_spans(lambda: verify.run_test_binaries(binaries))
    codes = [code for _name, code, _elapsed, _output in results]
    assert codes == [0] * count, f"exit codes {codes}: " + " | ".join(
        output.strip() for _name, _code, _elapsed, output in results
    )
    assert len(spans) == count
    assert max(start for start, _end in spans) < min(end for _start, end in spans)
    observed = order.read_text(encoding="utf-8")
    assert observed.count("S") == count
    assert observed.count("E") == count


def test_rust_test_binaries_of_one_package_fail_when_the_harness_serializes(
    tmp_path: Path,
) -> None:
    package = tmp_path / "pkg"
    package.mkdir()
    order = tmp_path / "order.txt"
    order.touch()
    count = 2
    slot = threading.Semaphore(1)
    global_slot = threading.Semaphore(verify.RUST_TEST_GLOBAL_CONCURRENCY)
    with (
        mock.patch.object(verify, "subprocess", holding_shim(order)),
        mock.patch.object(verify, "kill_timed_gate_group"),
        mock.patch.object(verify, "RUST_TEST_BINARY_TIMEOUT_SECONDS", 600),
    ):
        results, spans = record_in_flight_spans(
            lambda: [
                verify.run_one_test_binary(
                    (f"fake{index}", "/holding", str(package), slot, None, global_slot)
                )
                for index in range(count)
            ]
        )
    codes = [code for _name, code, _elapsed, _output in results]
    assert codes == [0] * count, f"exit codes {codes}"
    assert all(
        first[1] <= second[0] or second[1] <= first[0] for first, second in combinations(spans, 2)
    )


def test_hung_rust_test_binary_is_terminated_and_fails_the_gate(tmp_path: Path) -> None:
    package = tmp_path / "package"
    package.mkdir()
    script = tmp_path / "hung_test.sh"
    script.write_text("#!/bin/sh\nsleep 600\n", encoding="utf-8")
    script.chmod(0o755)
    with mock.patch.object(verify, "RUST_TEST_BINARY_TIMEOUT_SECONDS", 1):
        results = verify.run_test_binaries([("hung", str(script), str(package))])
    name, code, _elapsed, output = results[0]
    assert name == "hung"
    assert code == verify.RUST_TEST_BINARY_TIMEOUT_EXIT_CODE
    assert "runner limit" in output
    assert "testing-policy.md rule 8" in output


def test_rust_test_child_env_strips_make_jobserver_keys() -> None:
    source = {
        "PATH": "/usr/bin",
        "HOME": "/var/empty",
        "MAKEFLAGS": "--jobserver-auth=3,4",
        "CARGO_MAKEFLAGS": "-j --jobserver-auth=3,4",
        "MAKELEVEL": "1",
        "MFLAGS": "-j",
    }
    env = verify.rust_test_child_env(source)
    for key in verify.RUST_TEST_JOBSERVER_ENV_KEYS:
        assert key not in env
    assert env["PATH"] == "/usr/bin"
    assert env["HOME"] == "/var/empty"


def test_rust_test_compile_env_strips_symbols_from_test_binaries() -> None:
    env = verify.rust_test_compile_env({"PATH": "/usr/bin", "RUSTFLAGS": ""})
    assert verify.RUST_TEST_STRIP_FLAGS == "-C strip=symbols"
    assert "-C strip=symbols" in env["RUSTFLAGS"]


def test_rust_test_binaries_cap_their_own_test_threads() -> None:
    env = verify.rust_test_child_env({"PATH": "/usr/bin"})
    assert env["RUST_TEST_THREADS"] == str(verify.RUST_TEST_THREADS_PER_BINARY)
    assert verify.RUST_TEST_THREADS_PER_BINARY >= 1
    assert (
        verify.RUST_TEST_CONCURRENCY * verify.RUST_TEST_THREADS_PER_BINARY
        <= verify.RUST_TEST_MAX_HOST_THREADS
    )


def test_cargo_test_binaries_compile_into_an_isolated_target_dir() -> None:
    captured: dict[str, object] = {}

    def fake_run(command: list[str], **kwargs: object) -> subprocess.CompletedProcess[str]:
        captured["command"] = list(command)
        captured["env"] = kwargs.get("env")
        return subprocess.CompletedProcess(command, 0, stdout="", stderr="")

    with mock.patch.object(subprocess, "run", side_effect=fake_run):
        code, binaries = verify.cargo_test_binaries()
    assert code == 0
    assert binaries == []
    command = captured["command"]
    assert isinstance(command, list)
    assert "--target-dir" in command
    assert command[command.index("--target-dir") + 1] == str(verify.RUST_TEST_TARGET_DIR)
    env = captured["env"]
    assert isinstance(env, dict)
    for key in verify.RUST_TEST_JOBSERVER_ENV_KEYS:
        assert key not in env
    assert "-C strip=symbols" in env["RUSTFLAGS"]


def test_cargo_test_compile_covers_the_workspace_and_cdylib_refresh_builds_only_the_dylib(
    tmp_path: Path,
) -> None:
    commands: dict[str, list[str]] = {}

    def fake_run(command: list[str], **_kwargs: object) -> subprocess.CompletedProcess[str]:
        commands[command[1]] = list(command)
        return subprocess.CompletedProcess(command, 0, stdout="", stderr="")

    with (
        mock.patch.object(verify, "RUST_TEST_TARGET_DIR", tmp_path),
        mock.patch("tools.verify.subprocess.run", side_effect=fake_run),
        mock.patch("tools.verify_rust_cache.subprocess.run", side_effect=fake_run),
    ):
        code, binaries = verify.cargo_test_binaries()
        cdylib_code = verify_rust_cache.refresh_runtime_cdylib(
            tmp_path, repo_root=verify.REPO_ROOT, env={}
        )
    assert code == 0
    assert binaries == []
    assert cdylib_code == 0
    assert sorted(commands) == ["build", "test"]
    test_command = commands["test"]
    cdylib_command = commands["build"]
    assert test_command == [
        "cargo",
        "test",
        *verify.CARGO_TEST_TARGETS,
        "--no-run",
        "--message-format=json",
        "--target-dir",
        str(tmp_path),
    ]
    assert cdylib_command == [
        "cargo",
        "build",
        "-p",
        verify_rust_cache.RUNTIME_CDYLIB_PACKAGE,
        "--features",
        verify_rust_cache.RUNTIME_CDYLIB_FEATURES,
        "--target-dir",
        str(tmp_path),
    ]
    assert "--workspace" in test_command
    assert "--workspace" not in cdylib_command
    assert "--package" not in cdylib_command
    assert test_command[test_command.index("--target-dir") + 1] == str(tmp_path)
    assert cdylib_command[cdylib_command.index("--target-dir") + 1] == str(tmp_path)


def test_cargo_test_compile_does_not_rebuild_the_workspace_for_the_runtime_cdylib(
    tmp_path: Path,
) -> None:
    commands: list[list[str]] = []

    def fake_run(command: list[str], **_kwargs: object) -> subprocess.CompletedProcess[str]:
        commands.append(list(command))
        return subprocess.CompletedProcess(command, 0, stdout="", stderr="")

    with (
        mock.patch.object(verify, "RUST_TEST_TARGET_DIR", tmp_path),
        mock.patch("tools.verify_rust_cache.subprocess.run", side_effect=fake_run),
    ):
        code = verify_rust_cache.refresh_runtime_cdylib(
            tmp_path, repo_root=verify.REPO_ROOT, env={}
        )
    assert code == 0
    assert len(commands) == 1
    assert commands[0][:4] == ["cargo", "build", "-p", "unitas-runtime"]
    assert commands[0][4:6] == ["--features", "device"]
    assert "--workspace" not in commands[0]


def test_rust_test_suite_limit_matches_the_recorded_suite_budget() -> None:
    makefile = (verify.REPO_ROOT / "Makefile").read_text(encoding="utf-8")
    assert verify.lane_enforced_limit(makefile, "test") == str(
        verify.RUST_TEST_SUITE_TIMEOUT_SECONDS
    )


def test_rust_test_suite_limit_fits_inside_the_gate_budget() -> None:
    makefile = (verify.REPO_ROOT / "Makefile").read_text(encoding="utf-8")
    gate_budget = verify.lane_enforced_limit(makefile, "verify")
    assert gate_budget is not None
    assert int(gate_budget) >= verify.RUST_TEST_SUITE_TIMEOUT_SECONDS


def test_every_dotnet_suite_runs_under_a_runner_level_timeout() -> None:
    makefile = (verify.REPO_ROOT / "Makefile").read_text(encoding="utf-8")
    assert "run-once dotnet-test-playerhost $(DOTNET_SHARD_TIMEOUT_SECONDS)" in makefile, (
        "the PlayerHost suite runs under the per-suite runner limit"
    )
    assert "timed dotnet-stage $(VERIFY_BUDGET_SECONDS)" in makefile, (
        "the editor-bundle staging step runs under a runner-level timeout"
    )
    suites = (
        "bridge/Unitas.Bridge.Tests/bin/Release/net8.0/Unitas.Bridge.Tests",
        "bridge/Unitas.PlayerHost.Tests/bin/Release/net8.0/Unitas.PlayerHost.Tests",
        "$(EDITOR_TEST_BINARY)",
    )
    for target in ("dotnet-test-run", "bridge-test-shards", "editor-test-shards"):
        recipe = makefile_target_recipe(makefile, target)
        assert recipe, f"the Makefile has no {target} recipe"
        for line in recipe:
            if not any(suite in line for suite in suites):
                continue
            assert "verify.py timed " in line or "verify.py run-once " in line, (
                f"the .NET suite in {target} runs without a runner-level timeout: {line}"
            )


def makefile_target_recipe(makefile: str, target: str) -> list[str]:
    lines = makefile.splitlines()
    start = lines.index(f"{target}:")
    recipe: list[str] = []
    for line in lines[start + 1 :]:
        if line and not line[0].isspace():
            break
        recipe.append(line)
    return recipe


def test_hung_rust_test_binary_is_killed_when_the_suite_budget_is_spent(
    tmp_path: Path,
) -> None:
    package = tmp_path / "package"
    package.mkdir()
    script = tmp_path / "ok_test.sh"
    script.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
    script.chmod(0o755)
    clock = FakeClock(time.monotonic() - verify.RUST_TEST_SUITE_TIMEOUT_SECONDS * 4)
    with mock.patch.object(verify_timed, "HostContention"):
        window = verify.ContentionWindow(verify.RUST_TEST_SUITE_TIMEOUT_SECONDS, clock)
    results = verify.run_test_binaries(
        [("skipped", str(script), str(package))],
        window=window,
    )
    name, code, _elapsed, output = results[0]
    assert name == "skipped"
    assert code == verify.RUST_TEST_BINARY_TIMEOUT_EXIT_CODE
    assert "was not started" in output
    assert "suite runner limit" in output
    assert "testing-policy.md rule 8" in output


def test_rust_test_gate_streams_each_binary_result(tmp_path: Path) -> None:
    package = tmp_path / "package"
    package.mkdir()

    def fake_run(
        item: verify.RustTestTask,
        window: verify.ContentionWindow | None = verify.NO_LIVE_WINDOW,
    ) -> tuple[str, int, float, str]:
        del window
        name, _executable, _package_dir, package_slot, _heavy_slot, _global_slot = item
        with package_slot:
            return name, 0, 0.01, ""

    stream = io.StringIO()
    with (
        mock.patch.object(verify, "run_one_test_binary", side_effect=fake_run),
        contextlib.redirect_stdout(stream),
    ):
        verify.run_test_binaries(
            [("alpha", "/bin/true", str(package)), ("beta", "/bin/true", str(package))]
        )
    streamed = stream.getvalue()
    assert "rust test alpha: exit 0" in streamed
    assert "rust test beta: exit 0" in streamed


def test_rust_test_suite_deadline_extends_with_the_host_contention() -> None:
    clock = FakeClock(time.monotonic())
    with mock.patch.object(verify_timed, "HostContention") as contention:
        contention.return_value.share.return_value = HOST_CONTENTION_SHARE
        window = verify.ContentionWindow(verify.RUST_TEST_SUITE_TIMEOUT_SECONDS, clock)
        clock.now += verify_timed.CONTENTION_SAMPLE_SECONDS * 2
        share = window.current_share()
        deadline = window.current_deadline()
        timeout = verify.rust_test_binary_timeout(window)
    assert share == HOST_CONTENTION_SHARE
    assert deadline == window.started + verify.RUST_TEST_SUITE_TIMEOUT_SECONDS * 2.0
    assert timeout == verify.RUST_TEST_BINARY_TIMEOUT_SECONDS * 2.0


def test_rust_test_binary_timeout_scales_with_host_contention() -> None:
    verify.reset_rust_test_timeout_scale()
    with mock.patch.object(verify, "host_contention_share", return_value=0.0):
        verify.sample_rust_test_timeout_scale()
        assert verify.rust_test_binary_timeout() == verify.RUST_TEST_BINARY_TIMEOUT_SECONDS
    verify.reset_rust_test_timeout_scale()
    with mock.patch.object(verify, "host_contention_share", return_value=0.5):
        verify.sample_rust_test_timeout_scale()
        assert verify.rust_test_binary_timeout() == verify.RUST_TEST_BINARY_TIMEOUT_SECONDS * 2.0
    verify.reset_rust_test_timeout_scale()
    with mock.patch.object(verify, "host_contention_share", return_value=0.9):
        verify.sample_rust_test_timeout_scale()
        assert verify.rust_test_binary_timeout() == verify.RUST_TEST_BINARY_TIMEOUT_SECONDS * 3.0
    verify.reset_rust_test_timeout_scale()


def test_placeholder_tokens_are_detected() -> None:
    corpus = {"testing-policy.md": "RALPH-FACT: test_command: REPLACE-ME"}
    findings = verify.check_placeholders(corpus)
    assert findings == ["testing-policy.md: placeholder token 'REPLACE-ME' remains"]


def test_protected_verification_rules_are_enforced() -> None:
    corpus = verify.read_policy_corpus()
    assert verify.check_protected_verification_rules(corpus) == []
    weakened = {
        "verification-policy.md": corpus["verification-policy.md"].replace(
            "Time limits are judged on contention-adjusted time:",
            "A timed step gets one re-run:",
        )
    }
    assert verify.check_protected_verification_rules(weakened) == [
        "verification-policy.md: missing protected rule "
        "'time limits are judged on contention-adjusted time:'"
    ]


def test_duplicate_fact_keys_are_detected() -> None:
    corpus = {
        "testing-policy.md": "RALPH-FACT: test_command: a\nRALPH-FACT: test_command: b\n",
    }
    findings = verify.check_fact_keys(corpus)
    assert findings == ["testing-policy.md: RALPH-FACT key 'test_command' occurs 2 times"]


def test_unapproved_command_tool_is_detected() -> None:
    corpus = {"testing-policy.md": "RALPH-COMMAND: ./run-tests.sh\n"}
    findings = verify.check_commands(corpus)
    assert findings == ["testing-policy.md:1: RALPH-COMMAND tool './run-tests.sh' is not approved"]


def test_unknown_guard_enforcer_is_detected() -> None:
    corpus = {"testing-policy.md": _guard_table("deterministic: make nowhere")}
    findings = verify.check_guard_enforcement(corpus, ["make verify"])
    assert findings == ["testing-policy.md: guard row 1 references unknown enforcer 'make nowhere'"]


def test_advisory_guard_enforcement_is_accepted() -> None:
    corpus = {
        "testing-policy.md": _guard_table("advisory: no gate exists; review: when a gate lands")
    }
    assert verify.check_guard_enforcement(corpus, []) == []


def test_budget_consistency_reports_a_limit_the_makefile_does_not_enforce(
    tmp_path: Path,
) -> None:
    policy_dir = tmp_path / "policy"
    policy_dir.mkdir()
    (policy_dir / "verification-policy.md").write_text(
        "RALPH-FACT: authoritative_verify_command: make verify\n"
        "RALPH-FACT: verification_enforced_limit: 124 seconds\n"
        "RALPH-FACT: fast_path_command: make verify\n"
        "RALPH-FACT: fast_path_enforced_limit: 30 seconds\n",
        encoding="utf-8",
    )
    (policy_dir / "testing-policy.md").write_text(
        "RALPH-FACT: test_command: make test\nRALPH-FACT: suite_enforced_limit: 61 seconds\n",
        encoding="utf-8",
    )
    makefile = tmp_path / "Makefile"
    makefile.write_text(
        "VERIFY_BUDGET_SECONDS := 30\nSUITE_BUDGET_SECONDS := 61\n", encoding="utf-8"
    )
    with (
        mock.patch.object(verify, "MAKEFILE", makefile),
        mock.patch.object(verify, "POLICY_DIR", policy_dir),
    ):
        findings = verify.check_budget_consistency()
    assert findings == [
        "the Makefile enforces 30s for `make verify` but verification-policy.md "
        "records verification_enforced_limit 124s"
    ]


def test_repository_has_no_bypass_markers() -> None:
    assert verify.check_bypass() == []


def test_bypass_marker_in_source_is_detected(tmp_path: Path) -> None:
    source = tmp_path / "sample.py"
    source.write_text("value = 1  # noqa: E501\n", encoding="utf-8")
    findings = verify.bypass_findings_in(source)
    assert any("noqa" in finding for finding in findings)


def _write_clean_pyproject(root: Path) -> Path:
    path = root / "pyproject.toml"
    path.write_text(
        "# Governed by docs/ralph-workflow-policy/linting-policy.md\n"
        "[tool.ruff.lint]\n"
        'select = ["ALL"]\n'
        "ignore = [\n"
        '    "COM812", # reason: conflicts with ruff format\n'
        "]\n"
        "[tool.mypy]\n"
        "strict = true\n",
        encoding="utf-8",
    )
    return path


def _write_clean_rust_workspace(root: Path) -> Path:
    manifest = root / "Cargo.toml"
    manifest.write_text(
        "# Governed by docs/ralph-workflow-policy/linting-policy.md\n"
        "[workspace]\n"
        'members = ["crates/alpha"]\n'
        "[workspace.lints.rust]\n"
        'warnings = "deny"\n'
        'unsafe_code = "forbid"\n'
        'unnecessary_transmutes = "deny"\n'
        'static_mut_refs = "deny"\n'
        "[workspace.lints.clippy]\n"
        'all = { level = "deny", priority = -1 }\n'
        'pedantic = { level = "deny", priority = -1 }\n'
        'unwrap_used = "deny"\n'
        'expect_used = "deny"\n'
        'panic = "deny"\n'
        'todo = "deny"\n'
        'unimplemented = "deny"\n'
        'dbg_macro = "deny"\n'
        "# clean-code-policy.md bans doc comments\n"
        'missing_errors_doc = "allow"\n',
        encoding="utf-8",
    )
    member = root / "crates" / "alpha"
    member.mkdir(parents=True, exist_ok=True)
    (member / "Cargo.toml").write_text(
        "[package]\n"
        'name = "alpha"\n'
        'version = "0.1.0"\n'
        'edition = "2021"\n'
        "[lints]\n"
        "workspace = true\n",
        encoding="utf-8",
    )
    return manifest


ZONE_REGISTRY_ENTRY = (
    "[[zones]]\n"
    'path = "crates/zone-crate"\n'
    'language = "rust"\n'
    'purpose = "test zone"\n'
    'invariants = ["test invariant"]\n'
    "unsafe_block_count = 0\n"
)


def _write_zone_registry(root: Path, entry: str = ZONE_REGISTRY_ENTRY) -> Path:
    registry = root / "tools" / "unsafe-zones.toml"
    registry.parent.mkdir(parents=True, exist_ok=True)
    registry.write_text(entry, encoding="utf-8")
    return registry


def _write_zone_member(root: Path) -> Path:
    member = root / "crates" / "zone-crate"
    member.mkdir(parents=True, exist_ok=True)
    (member / "Cargo.toml").write_text(
        "[package]\n"
        'name = "zone-crate"\n'
        'version = "0.1.0"\n'
        'edition = "2024"\n'
        "[lints.rust]\n"
        'warnings = "deny"\n'
        'unsafe_code = "allow"\n'
        'unnecessary_transmutes = "deny"\n'
        'static_mut_refs = "deny"\n'
        'unsafe_op_in_unsafe_fn = "deny"\n'
        'improper_ctypes = "deny"\n'
        'improper_ctypes_definitions = "deny"\n'
        "[lints.clippy]\n"
        'all = { level = "deny", priority = -1 }\n'
        'pedantic = { level = "deny", priority = -1 }\n'
        'unwrap_used = "deny"\n'
        'expect_used = "deny"\n'
        'panic = "deny"\n'
        'todo = "deny"\n'
        'unimplemented = "deny"\n'
        'dbg_macro = "deny"\n'
        'missing_errors_doc = "allow"\n'
        'undocumented_unsafe_blocks = "deny"\n'
        'missing_safety_doc = "deny"\n'
        'multiple_unsafe_ops_per_block = "deny"\n'
        'ptr_as_ptr = "deny"\n'
        'cast_ptr_alignment = "deny"\n'
        'as_ptr_cast_mut = "deny"\n'
        'borrow_as_ptr = "deny"\n'
        'transmute_ptr_to_ptr = "deny"\n',
        encoding="utf-8",
    )
    return member


def test_bypass_audit_accepts_registered_zone_lint_table(tmp_path: Path) -> None:
    _write_clean_pyproject(tmp_path)
    _write_clean_rust_workspace(tmp_path)
    member = _write_zone_member(tmp_path)
    findings = verify.check_bypass(tmp_path)
    assert any("member crate must set [lints] workspace = true" in f for f in findings)
    _write_zone_registry(tmp_path)
    assert verify.check_bypass(tmp_path) == []
    manifest = member / "Cargo.toml"
    manifest.write_text(
        manifest.read_text(encoding="utf-8").replace(
            'unsafe_code = "allow"', 'unsafe_code = "deny"'
        ),
        encoding="utf-8",
    )
    assert verify.check_bypass(tmp_path) == []


def test_zone_gate_accepts_compliant_zone(tmp_path: Path) -> None:
    _write_clean_rust_workspace(tmp_path)
    _write_zone_member(tmp_path)
    _write_zone_registry(tmp_path)
    assert verify.check_zones(tmp_path) == []


def test_zone_gate_flags_lint_table_mismatch(tmp_path: Path) -> None:
    _write_clean_rust_workspace(tmp_path)
    member = _write_zone_member(tmp_path)
    _write_zone_registry(tmp_path)
    manifest = member / "Cargo.toml"
    manifest.write_text(
        manifest.read_text(encoding="utf-8").replace(
            'unsafe_code = "allow"', 'unsafe_code = "forbid"'
        ),
        encoding="utf-8",
    )
    findings = verify.check_zones(tmp_path)
    assert any("zone rust lint 'unsafe_code' must be 'allow'" in f for f in findings)
    manifest.write_text(
        manifest.read_text(encoding="utf-8").replace(
            'undocumented_unsafe_blocks = "deny"', 'undocumented_unsafe_blocks = "allow"'
        ),
        encoding="utf-8",
    )
    findings = verify.check_zones(tmp_path)
    assert any(
        "zone clippy lint 'undocumented_unsafe_blocks' must be 'deny'" in f for f in findings
    )


def test_zone_gate_flags_unsafe_outside_zone(tmp_path: Path) -> None:
    _write_clean_rust_workspace(tmp_path)
    _write_zone_member(tmp_path)
    _write_zone_registry(tmp_path)
    source = tmp_path / "crates" / "alpha" / "lib.rs"
    source.write_text(
        '#[unsafe(export_name = "alpha_free")]\n'
        'pub extern "C" fn alpha_free() {}\n'
        "pub fn leak() { unsafe { } }\n",
        encoding="utf-8",
    )
    findings = verify.check_zones(tmp_path)
    outside = [f for f in findings if "unsafe construct outside a registered unsafe zone" in f]
    assert outside == [
        f"{source.relative_to(tmp_path)}:3: unsafe construct outside a registered unsafe zone"
    ]


def test_zone_gate_flags_unsafe_block_count_mismatch(tmp_path: Path) -> None:
    _write_clean_rust_workspace(tmp_path)
    member = _write_zone_member(tmp_path)
    _write_zone_registry(
        tmp_path, ZONE_REGISTRY_ENTRY.replace("unsafe_block_count = 0", "unsafe_block_count = 1")
    )
    source = member / "lib.rs"
    source.write_text("pub fn zero() -> i32 { 0 }\n", encoding="utf-8")
    findings = verify.check_zones(tmp_path)
    assert any("registered unsafe block count 1 differs from actual 0" in f for f in findings)
    _write_zone_registry(tmp_path)
    source.write_text("pub fn leak() { unsafe { } }\n", encoding="utf-8")
    findings = verify.check_zones(tmp_path)
    assert any("registered unsafe block count 0 differs from actual 1" in f for f in findings)


def test_zone_gate_flags_link_time_symbol_alias(tmp_path: Path) -> None:
    _write_clean_rust_workspace(tmp_path)
    build = tmp_path / "crates" / "alpha" / "build.rs"
    build.write_text(
        'fn main() { println!("cargo:rustc-cdylib-link-arg=-Wl,-alias,_mangled,_stable"); }\n',
        encoding="utf-8",
    )
    findings = verify.check_zones(tmp_path)
    assert any("link-time symbol alias is banned" in f for f in findings)


def _write_clean_csharp_configs(root: Path) -> None:
    (root / "Directory.Build.props").write_text(
        "<!-- Governed by docs/ralph-workflow-policy/linting-policy.md -->\n"
        "<Project>\n"
        "  <PropertyGroup>\n"
        "    <Nullable>enable</Nullable>\n"
        "    <TreatWarningsAsErrors>true</TreatWarningsAsErrors>\n"
        "    <AnalysisMode>All</AnalysisMode>\n"
        "    <AnalysisLevel>latest-all</AnalysisLevel>\n"
        "    <EnforceCodeStyleInBuild>true</EnforceCodeStyleInBuild>\n"
        "  </PropertyGroup>\n"
        "</Project>\n",
        encoding="utf-8",
    )
    proj_dir = root / "bridge" / "Sample"
    proj_dir.mkdir(parents=True, exist_ok=True)
    (proj_dir / "Sample.csproj").write_text(
        '<Project Sdk="Microsoft.NET.Sdk">\n'
        "  <PropertyGroup>\n"
        "    <TargetFramework>net8.0</TargetFramework>\n"
        "  </PropertyGroup>\n"
        "</Project>\n",
        encoding="utf-8",
    )
    (root / ".editorconfig").write_text(
        "root = true\n"
        "[*.cs]\n"
        "# Unity API signature compatibility\n"
        "dotnet_diagnostic.CA1002.severity = none\n",
        encoding="utf-8",
    )


def test_bypass_audit_flags_ruff_select_without_all_and_ignore_without_reason(
    tmp_path: Path,
) -> None:
    _write_clean_pyproject(tmp_path)
    assert verify.check_bypass(tmp_path) == []
    (tmp_path / "pyproject.toml").write_text(
        '[tool.ruff.lint]\nselect = ["E", "F"]\n',
        encoding="utf-8",
    )
    findings = verify.check_bypass(tmp_path)
    assert any("select must contain 'ALL'" in finding for finding in findings)
    (tmp_path / "pyproject.toml").write_text(
        '[tool.ruff.lint]\nselect = ["ALL"]\nignore = [\n    "COM812",\n]\n',
        encoding="utf-8",
    )
    findings = verify.check_bypass(tmp_path)
    assert any("COM812" in finding and "lacks a reason comment" in finding for finding in findings)


def test_bypass_audit_requires_reasons_for_single_quoted_ruff_ignores(tmp_path: Path) -> None:
    cases = (
        ("ignore = ['COM812']", 3),
        ("ignore = [\n    'COM812',\n]", 4),
        ("ignore = [\n    'COM812', 'D203',\n]", 4),
        ("ignore = ['COM812',\n]", 3),
        ("ignore = [\n    'COM812']", 4),
    )
    for index, (ignore, line) in enumerate(cases):
        root = tmp_path / str(index)
        root.mkdir()
        path = root / "pyproject.toml"
        text = f"[tool.ruff.lint]\nselect = ['ALL']\n{ignore}\n"
        lines = text.splitlines(keepends=True)
        lines[line - 1] = lines[line - 1].rstrip() + " # formatter conflict\n"
        path.write_text("".join(lines), encoding="utf-8")
        assert verify.check_bypass(root) == [], repr(ignore)
        path.write_text(text, encoding="utf-8")
        rules = ("COM812", "D203") if "D203" in ignore else ("COM812",)
        assert verify.check_bypass(root) == [
            f"pyproject.toml:{line}: ruff ignore entry {rule!r} lacks a reason comment"
            for rule in rules
        ], repr(ignore)


def test_bypass_audit_requires_reasons_for_quoted_ruff_ignore_keys(tmp_path: Path) -> None:
    path = tmp_path / "pyproject.toml"
    for key in ('"ignore"', "'ignore'"):
        text = f"[tool.ruff.lint]\nselect = ['ALL']\n{key} = ['COM812']"
        path.write_text(f"{text} # formatter conflict\n", encoding="utf-8")
        assert verify.check_bypass(tmp_path) == [], key
        path.write_text(f"{text}\n", encoding="utf-8")
        assert verify.check_bypass(tmp_path) == [
            "pyproject.toml:3: ruff ignore entry 'COM812' lacks a reason comment"
        ], key


def test_bypass_audit_requires_reasons_for_escaped_ruff_ignore_keys(tmp_path: Path) -> None:
    path = tmp_path / "pyproject.toml"
    text = '[tool.ruff.lint]\nselect = ["ALL"]\n"\\u0069gnore" = ["COM812"]'
    path.write_text(f"{text} # formatter conflict\n", encoding="utf-8")
    assert verify.check_bypass(tmp_path) == []
    path.write_text(f"{text}\n", encoding="utf-8")
    assert verify.check_bypass(tmp_path) == [
        "pyproject.toml:3: ruff ignore entry 'COM812' lacks a reason comment"
    ]


def test_bypass_audit_requires_reasons_for_escaped_ruff_ignore_entries(tmp_path: Path) -> None:
    path = tmp_path / "pyproject.toml"
    path.write_text(
        '[tool.ruff.lint]\nselect = ["ALL"]\nignore = [\n    "\\u0043OM812",\n]\n',
        encoding="utf-8",
    )
    assert verify.check_bypass(tmp_path) == [
        "pyproject.toml:4: ruff ignore entry 'COM812' lacks a reason comment"
    ]
    path.write_text(
        '[tool.ruff.lint]\nselect = ["ALL"]\nignore = [\n'
        '    "\\u0043OM812", # reason: formatter conflict\n]\n',
        encoding="utf-8",
    )
    assert verify.check_bypass(tmp_path) == []


def test_bypass_audit_requires_reasons_for_ruff_ignore_entries_with_delimiters(
    tmp_path: Path,
) -> None:
    path = tmp_path / "pyproject.toml"
    for entries in ('["A#B", "COM812"]', '["A]B", "COM812"]'):
        path.write_text(
            f'[tool.ruff.lint]\nselect = ["ALL"]\nignore = {entries}\n',
            encoding="utf-8",
        )
        findings = verify.check_bypass(tmp_path)
        assert any(
            "ruff ignore entry 'COM812' lacks a reason comment" in finding for finding in findings
        ), entries


def test_bypass_audit_requires_reasons_for_escaped_rust_lint_keys(tmp_path: Path) -> None:
    _write_clean_pyproject(tmp_path)
    manifest = _write_clean_rust_workspace(tmp_path)
    text = manifest.read_text(encoding="utf-8")
    manifest.write_text(
        text.replace(
            '# clean-code-policy.md bans doc comments\nmissing_errors_doc = "allow"\n',
            '"missing_\\u0064ocs" = "allow"\n',
        ),
        encoding="utf-8",
    )
    assert verify.check_bypass(tmp_path) == [
        "Cargo.toml:18: lint 'missing_docs' set to 'allow' lacks a reason comment"
    ]
    manifest.write_text(
        text.replace(
            'missing_errors_doc = "allow"',
            '"missing_\\u0064ocs" = "allow" # clean-code-policy.md bans doc comments',
        ),
        encoding="utf-8",
    )
    assert verify.check_bypass(tmp_path) == []


def test_bypass_audit_flags_escaped_mypy_weakening_keys(tmp_path: Path) -> None:
    path = tmp_path / "pyproject.toml"
    path.write_text(
        '[tool.ruff.lint]\nselect = ["ALL"]\n[tool.mypy]\nstrict = true\n',
        encoding="utf-8",
    )
    assert verify.check_bypass(tmp_path) == []
    path.write_text(
        '[tool.ruff.lint]\nselect = ["ALL"]\n[tool.mypy]\nstrict = true\n'
        '"disable_\\u0065rror_code" = ["all"]\n',
        encoding="utf-8",
    )
    assert verify.check_bypass(tmp_path) == [
        "pyproject.toml:5: mypy-disable-error-code configuration bypass"
    ]


def test_bypass_audit_flags_quoted_and_escaped_mypy_values(tmp_path: Path) -> None:
    path = tmp_path / "pyproject.toml"
    for value in ("'silent'", '"sil\\u0065nt"'):
        path.write_text(
            '[tool.ruff.lint]\nselect = ["ALL"]\n[tool.mypy]\nstrict = true\n'
            f"follow_imports = {value}\n",
            encoding="utf-8",
        )
        assert verify.check_bypass(tmp_path) == [
            "pyproject.toml:5: mypy-follow-imports-silent configuration bypass"
        ], value
    path.write_text(
        '[tool.ruff.lint]\nselect = ["ALL"]\n[tool.mypy]\nstrict = true\n'
        'follow_imports = "normal"\n',
        encoding="utf-8",
    )
    assert verify.check_bypass(tmp_path) == []


def test_bypass_audit_flags_unopted_member_crate_and_missing_warnings_deny(
    tmp_path: Path,
) -> None:
    _write_clean_pyproject(tmp_path)
    _write_clean_rust_workspace(tmp_path)
    assert verify.check_bypass(tmp_path) == []
    (tmp_path / "crates" / "alpha" / "Cargo.toml").write_text(
        '[package]\nname = "alpha"\nversion = "0.1.0"\nedition = "2021"\n',
        encoding="utf-8",
    )
    findings = verify.check_bypass(tmp_path)
    assert any("member crate must set [lints] workspace = true" in finding for finding in findings)
    manifest = _write_clean_rust_workspace(tmp_path)
    text = manifest.read_text(encoding="utf-8")
    manifest.write_text(text.replace('warnings = "deny"\n', ""), encoding="utf-8")
    findings = verify.check_bypass(tmp_path)
    assert any("warnings = 'deny'" in finding for finding in findings)


def test_bypass_audit_accepts_registered_unsafe_zone_with_own_lints(tmp_path: Path) -> None:
    _write_clean_pyproject(tmp_path)
    _write_clean_rust_workspace(tmp_path)
    zone_manifest = tmp_path / "crates" / "alpha" / "Cargo.toml"
    zone_manifest.write_text(
        "[package]\n"
        'name = "alpha"\n'
        'version = "0.1.0"\n'
        'edition = "2024"\n'
        "[lints.rust]\n"
        'warnings = "deny"\n'
        'unnecessary_transmutes = "deny"\n'
        'static_mut_refs = "deny"\n'
        'unsafe_op_in_unsafe_fn = "deny"\n'
        'improper_ctypes = "deny"\n'
        'improper_ctypes_definitions = "deny"\n'
        "[lints.clippy]\n"
        'all = { level = "deny", priority = -1 }\n'
        'pedantic = { level = "deny", priority = -1 }\n'
        'unwrap_used = "deny"\n'
        'expect_used = "deny"\n'
        'panic = "deny"\n'
        'todo = "deny"\n'
        'unimplemented = "deny"\n'
        'dbg_macro = "deny"\n'
        'undocumented_unsafe_blocks = "deny"\n'
        'missing_safety_doc = "deny"\n'
        'multiple_unsafe_ops_per_block = "deny"\n'
        'ptr_as_ptr = "deny"\n'
        'cast_ptr_alignment = "deny"\n'
        'as_ptr_cast_mut = "deny"\n'
        'borrow_as_ptr = "deny"\n'
        'transmute_ptr_to_ptr = "deny"\n',
        encoding="utf-8",
    )
    findings = verify.check_bypass(tmp_path)
    assert any("member crate must set [lints] workspace = true" in finding for finding in findings)
    (tmp_path / "tools").mkdir(exist_ok=True)
    (tmp_path / "tools" / "unsafe-zones.toml").write_text(
        '[[zone]]\npath = "crates/alpha"\nlanguage = "rust"\npurpose = "ffi"\n'
        "invariants = []\nunsafe_blocks = 0\n",
        encoding="utf-8",
    )
    assert verify.check_bypass(tmp_path) == []
    zone_manifest.write_text(
        zone_manifest.read_text(encoding="utf-8").replace('unsafe_op_in_unsafe_fn = "deny"\n', ""),
        encoding="utf-8",
    )
    findings = verify.check_bypass(tmp_path)
    assert any("unsafe_op_in_unsafe_fn" in finding for finding in findings)


def test_bypass_audit_flags_missing_member_manifest(tmp_path: Path) -> None:
    _write_clean_pyproject(tmp_path)
    _write_clean_rust_workspace(tmp_path)
    assert verify.check_bypass(tmp_path) == []
    member = tmp_path / "crates" / "alpha" / "Cargo.toml"
    member.unlink()
    assert verify.check_bypass(tmp_path) == [
        f"{member.relative_to(tmp_path)}: workspace member Cargo.toml is missing"
    ]


def test_bypass_audit_checks_lint_inheritance_for_root_package(tmp_path: Path) -> None:
    _write_clean_pyproject(tmp_path)
    manifest = _write_clean_rust_workspace(tmp_path)
    text = manifest.read_text(encoding="utf-8") + '\n[package]\nname = "root"\nversion = "0.1.0"\n'
    manifest.write_text(text + "\n[lints]\nworkspace = true\n", encoding="utf-8")
    assert verify.check_bypass(tmp_path) == []
    manifest.write_text(text, encoding="utf-8")
    assert verify.check_bypass(tmp_path) == [
        "Cargo.toml: member crate must set [lints] workspace = true"
    ]


def test_bypass_audit_requires_explicit_rust_catalog_denies(tmp_path: Path) -> None:
    cases = (
        ("rust", "unnecessary_transmutes"),
        ("rust", "static_mut_refs"),
        ("clippy", "unwrap_used"),
        ("clippy", "expect_used"),
        ("clippy", "panic"),
        ("clippy", "todo"),
        ("clippy", "unimplemented"),
        ("clippy", "dbg_macro"),
    )
    for table, lint in cases:
        root = tmp_path / lint
        root.mkdir()
        _write_clean_pyproject(root)
        manifest = _write_clean_rust_workspace(root)
        assert verify.check_bypass(root) == [], lint
        text = manifest.read_text(encoding="utf-8")
        manifest.write_text(text.replace(f'{lint} = "deny"\n', ""), encoding="utf-8")
        assert verify.check_bypass(root) == [
            f"Cargo.toml: [workspace.lints.{table}] must set {lint} = 'deny'"
        ], lint


def test_bypass_audit_requires_clippy_group_priority(tmp_path: Path) -> None:
    groups = ("all", "pedantic")
    entries = ('"deny"', '{ level = "deny", priority = 0 }', '{ level = "deny", priority = -1.0 }')
    for index, (group, entry) in enumerate(product(groups, entries)):
        root = tmp_path / str(index)
        root.mkdir()
        _write_clean_pyproject(root)
        manifest = _write_clean_rust_workspace(root)
        assert verify.check_bypass(root) == [], (group, entry)
        text = manifest.read_text(encoding="utf-8")
        original = f'{group} = {{ level = "deny", priority = -1 }}'
        manifest.write_text(text.replace(original, f"{group} = {entry}"), encoding="utf-8")
        assert verify.check_bypass(root) == [
            f"Cargo.toml: [workspace.lints.clippy] must set {group} priority = -1"
        ], (group, entry)


def test_bypass_audit_flags_allow_or_warn_for_catalog_banned_lint(tmp_path: Path) -> None:
    _write_clean_pyproject(tmp_path)
    manifest = _write_clean_rust_workspace(tmp_path)
    assert verify.check_bypass(tmp_path) == []
    text = manifest.read_text(encoding="utf-8")
    manifest.write_text(
        text.replace('unwrap_used = "deny"', 'unwrap_used = "warn"'), encoding="utf-8"
    )
    findings = verify.check_bypass(tmp_path)
    assert any("catalog-banned lint 'unwrap_used'" in finding for finding in findings)
    _write_clean_rust_workspace(tmp_path)
    (tmp_path / "pyproject.toml").write_text(
        "[tool.ruff.lint]\n"
        'select = ["ALL"]\n'
        "ignore = [\n"
        '    "ANN401", # reason: attempted catalog bypass\n'
        "]\n",
        encoding="utf-8",
    )
    findings = verify.check_bypass(tmp_path)
    assert any("catalog-banned rule 'ANN401'" in finding for finding in findings)


def test_bypass_audit_flags_msbuild_warning_weakenings(tmp_path: Path) -> None:
    _write_clean_pyproject(tmp_path)
    _write_clean_csharp_configs(tmp_path)
    assert verify.check_bypass(tmp_path) == []
    csproj = tmp_path / "bridge" / "Sample" / "Sample.csproj"
    csproj.write_text(
        '<Project Sdk="Microsoft.NET.Sdk">\n'
        "  <PropertyGroup>\n"
        "    <TreatWarningsAsErrors>false</TreatWarningsAsErrors>\n"
        "    <NoWarn>CA1002</NoWarn>\n"
        "    <WarningsNotAsErrors>CS8618</WarningsNotAsErrors>\n"
        "  </PropertyGroup>\n"
        "</Project>\n",
        encoding="utf-8",
    )
    findings = verify.check_bypass(tmp_path)
    assert any("TreatWarningsAsErrors set to false" in finding for finding in findings)
    assert any("NoWarn" in finding for finding in findings)
    assert any("WarningsNotAsErrors" in finding for finding in findings)


def test_bypass_audit_flags_conditional_msbuild_warnings_as_errors_false(tmp_path: Path) -> None:
    _write_clean_pyproject(tmp_path)
    _write_clean_csharp_configs(tmp_path)
    csproj = tmp_path / "bridge" / "Sample" / "Sample.csproj"
    text = (
        '<Project Sdk="Microsoft.NET.Sdk">\n'
        "  <PropertyGroup>\n"
        "    <TreatWarningsAsErrors Condition=\"'$(Configuration)' == 'Debug'\">true"
        "</TreatWarningsAsErrors>\n"
        "  </PropertyGroup>\n"
        "</Project>\n"
    )
    csproj.write_text(text, encoding="utf-8")
    assert verify.check_bypass(tmp_path) == []
    csproj.write_text(text.replace(">true<", ">false<"), encoding="utf-8")
    assert verify.check_bypass(tmp_path) == [
        "bridge/Sample/Sample.csproj:3: TreatWarningsAsErrors set to false configuration bypass"
    ]


def test_bypass_audit_flags_suppress_message_global_suppressions_and_rust_expect(
    tmp_path: Path,
) -> None:
    _write_clean_pyproject(tmp_path)
    (tmp_path / "Clean.cs").write_text(
        "namespace Sample { public class Clean {} }\n", encoding="utf-8"
    )
    (tmp_path / "clean.rs").write_text(
        "pub fn add(a: i32, b: i32) -> i32 { a + b }\n", encoding="utf-8"
    )
    assert verify.check_bypass(tmp_path) == []
    (tmp_path / "Clean.cs").write_text(
        '[System.Diagnostics.CodeAnalysis.SuppressMessage("Design", "CA1000")]\n'
        "public class Weakened {}\n",
        encoding="utf-8",
    )
    (tmp_path / "GlobalSuppressions.cs").write_text("namespace Sample {}\n", encoding="utf-8")
    (tmp_path / "clean.rs").write_text(
        "#[expect(clippy::unwrap_used)]\npub fn run() {}\n",
        encoding="utf-8",
    )
    findings = verify.check_bypass(tmp_path)
    assert any("SuppressMessage" in finding for finding in findings)
    assert any("GlobalSuppressions.cs" in finding for finding in findings)
    assert any("rust expect attribute" in finding for finding in findings)


def test_bypass_audit_flags_analyzer_severity_downgrade_without_reason(tmp_path: Path) -> None:
    _write_clean_pyproject(tmp_path)
    _write_clean_csharp_configs(tmp_path)
    assert verify.check_bypass(tmp_path) == []
    (tmp_path / ".editorconfig").write_text(
        "root = true\n[*.cs]\ndotnet_diagnostic.CA1002.severity = none\n",
        encoding="utf-8",
    )
    findings = verify.check_bypass(tmp_path)
    assert any("analyzer severity downgrade" in finding for finding in findings)
    (tmp_path / ".editorconfig").write_text("root = true\n", encoding="utf-8")
    (tmp_path / ".globalconfig").write_text(
        "is_global = true\n# justified downgrade\ndotnet_diagnostic.CA1031.severity = suggestion\n",
        encoding="utf-8",
    )
    assert verify.check_bypass(tmp_path) == []
    (tmp_path / ".globalconfig").write_text(
        "is_global = true\ndotnet_diagnostic.CA1031.severity = suggestion\n",
        encoding="utf-8",
    )
    findings = verify.check_bypass(tmp_path)
    assert any(
        ".globalconfig" in finding and "analyzer severity downgrade" in finding
        for finding in findings
    )


def test_bypass_audit_requires_reasons_for_bulk_analyzer_severity(tmp_path: Path) -> None:
    cases = (
        (".editorconfig", "[*.cs]", "dotnet_analyzer_diagnostic.category-Performance", "none"),
        (".globalconfig", "is_global = true", "dotnet_analyzer_diagnostic", "silent"),
    )
    for index, (filename, header, key, severity) in enumerate(cases):
        root = tmp_path / str(index)
        member = root / "bridge"
        member.mkdir(parents=True)
        _write_clean_pyproject(root)
        config = member / filename
        setting = f"{key}.severity = {severity}\n"
        config.write_text(f"{header}\n# reason for the downgrade\n{setting}", encoding="utf-8")
        assert verify.check_bypass(root) == [], filename
        config.write_text(f"{header}\n{setting}", encoding="utf-8")
        path = config.relative_to(root)
        assert verify.check_bypass(root) == [
            f"{path}:2: analyzer severity downgrade to {severity!r} lacks a reason comment"
        ], filename


def test_bypass_audit_scans_clippy_toml_and_rustfmt_toml(tmp_path: Path) -> None:
    cases = ((".", ""), ("crates/alpha", "."))
    for index, (directory, prefix) in enumerate(cases):
        root = tmp_path / str(index)
        root.mkdir()
        _write_clean_pyproject(root)
        _write_clean_rust_workspace(root)
        member = root / directory
        clippy = member / f"{prefix}clippy.toml"
        rustfmt = member / f"{prefix}rustfmt.toml"
        clippy.write_text("cognitive-complexity-threshold = 25\n", encoding="utf-8")
        rustfmt.write_text("max_width = 100\n", encoding="utf-8")
        assert verify.check_bypass(root) == [], directory
        clippy.write_text("allow-unwrap-in-tests = true\n", encoding="utf-8")
        rustfmt.write_text("disable_all_formatting = true\n", encoding="utf-8")
        assert verify.check_bypass(root) == [
            f"{clippy.relative_to(root)}: allow-unwrap-in-tests bypass is forbidden",
            f"{rustfmt.relative_to(root)}: disable_all_formatting bypass is forbidden",
        ], directory


def test_comment_audit_allows_config_comments_and_flags_source_and_makefile_comments(
    tmp_path: Path,
) -> None:
    _write_clean_pyproject(tmp_path)
    (tmp_path / "Makefile").write_text("verify:\n\t@echo ok\n", encoding="utf-8")
    (tmp_path / "clean.py").write_text("VALUE = 1\n", encoding="utf-8")
    assert verify.check_comments(tmp_path) == []
    (tmp_path / "Makefile").write_text(
        "# comment in makefile\nverify:\n\t@echo ok\n", encoding="utf-8"
    )
    (tmp_path / "clean.py").write_text("# comment in python\nVALUE = 1\n", encoding="utf-8")
    findings = verify.check_comments(tmp_path)
    assert any("Makefile:1: comment token" in finding for finding in findings)
    assert any("clean.py:1: comment token" in finding for finding in findings)


def test_banned_construct_is_detected() -> None:
    tree = ast.parse("def run() -> None:\n    eval('1')\n")
    findings = verify.banned_findings("sample.py", tree)
    assert any("banned call eval" in finding for finding in findings)


def test_banned_raw_generic_type_is_detected(tmp_path: Path) -> None:
    source = tmp_path / "sample.cs"
    source.write_text("class C { List items; }\n", encoding="utf-8")
    findings = verify.banned_source_findings(source)
    assert any("raw generic type" in finding for finding in findings)
    source.write_text("class C { List<string> items; }\n", encoding="utf-8")
    assert verify.banned_source_findings(source) == []


def test_banned_any_downcast_is_detected(tmp_path: Path) -> None:
    source = tmp_path / "sample.rs"
    source.write_text("fn f(value: &std::any::Any) {}\n", encoding="utf-8")
    findings = verify.banned_source_findings(source)
    assert any("any type downcast" in finding for finding in findings)
    source.write_text("fn f(value: &str) {}\n", encoding="utf-8")
    assert verify.banned_source_findings(source) == []


def test_banned_unchecked_is_detected(tmp_path: Path) -> None:
    source = tmp_path / "sample.cs"
    source.write_text("class C { int x = unchecked(1); }\n", encoding="utf-8")
    findings = verify.banned_source_findings(source)
    assert any("unchecked" in finding for finding in findings)
    source.write_text("class C { int x = checked(1); }\n", encoding="utf-8")
    assert verify.banned_source_findings(source) == []


def test_banned_object_parameter_is_detected(tmp_path: Path) -> None:
    source = tmp_path / "sample.cs"
    source.write_text("class C { void Log(object item) {} }\n", encoding="utf-8")
    findings = verify.banned_source_findings(source)
    assert any("object parameter" in finding for finding in findings)
    source.write_text("class C { void Log(System.object item) {} }\n", encoding="utf-8")
    findings = verify.banned_source_findings(source)
    assert any("object parameter" in finding for finding in findings)


def test_banned_object_parameter_allows_unity_engine_object(tmp_path: Path) -> None:
    source = tmp_path / "sample.cs"
    source.write_text(
        "namespace UnityEngine\n"
        "{\n"
        "    public class Object\n"
        "    {\n"
        "        public string name { get; set; }\n"
        "        public void SetParent(Transform parent) {}\n"
        "    }\n"
        "    public class Component : Object\n"
        "    {\n"
        "        public void Compare(UnityEngine.Object other) {}\n"
        "    }\n"
        "}\n",
        encoding="utf-8",
    )
    assert verify.banned_source_findings(source) == []


def test_banned_source_skips_obj_and_bin_directories(tmp_path: Path) -> None:
    assert verify.skip_dir_name("obj", "UnityEngine")
    assert verify.skip_dir_name("bin", "UnityEngine")
    assert not verify.skip_dir_name("bin", "src")
    bridge_dir = tmp_path / "bridge" / "UnityEngine"
    obj_dir = bridge_dir / "obj"
    bin_dir = bridge_dir / "bin"
    bridge_dir.mkdir(parents=True)
    obj_dir.mkdir(parents=True)
    bin_dir.mkdir(parents=True)
    content = "class C { int x = unchecked(1); }\n"
    (bridge_dir / "Valid.cs").write_text(content, encoding="utf-8")
    (obj_dir / "Generated.cs").write_text(content, encoding="utf-8")
    (bin_dir / "Compiled.cs").write_text(content, encoding="utf-8")
    findings = verify.check_banned(root=tmp_path)
    assert any("Valid.cs" in finding for finding in findings)
    assert not any("Generated.cs" in finding for finding in findings)
    assert not any("Compiled.cs" in finding for finding in findings)


def test_banned_source_covers_source_directories_named_build_and_bin(
    tmp_path: Path,
) -> None:
    content = "class C { int x = unchecked(1); }\n"
    build_dir = tmp_path / "crates" / "unitas-build" / "tests" / "build"
    src_bin_dir = tmp_path / "crates" / "unitas-build" / "src" / "bin"
    build_dir.mkdir(parents=True)
    src_bin_dir.mkdir(parents=True)
    (build_dir / "Cases.cs").write_text(content, encoding="utf-8")
    (src_bin_dir / "Player.cs").write_text(content, encoding="utf-8")
    findings = verify.check_banned(root=tmp_path)
    assert any("tests/build/Cases.cs" in finding for finding in findings)
    assert any("src/bin/Player.cs" in finding for finding in findings)


def test_banned_unsafe_is_exempt_inside_a_zone_and_reported_outside_one(
    tmp_path: Path,
) -> None:
    _write_zone_registry(tmp_path)
    zone = tmp_path / "crates" / "zone-crate"
    zone.mkdir(parents=True)
    (zone / "lib.rs").write_text(
        "pub fn leak() {\n"
        "    unsafe {}\n"
        "}\n"
        "\n"
        "pub fn widen(value: u8) -> u16 {\n"
        "    unsafe { std::mem::transmute(value) }\n"
        "}\n",
        encoding="utf-8",
    )
    outside = tmp_path / "crates" / "alpha"
    outside.mkdir(parents=True)
    (outside / "lib.rs").write_text("pub fn leak() {\n    unsafe {}\n}\n", encoding="utf-8")
    findings = verify.check_banned(tmp_path)
    assert "crates/alpha/lib.rs:2: unsafe block" in findings
    assert "crates/zone-crate/lib.rs:2: unsafe block" not in findings
    assert "crates/zone-crate/lib.rs:6: transmute" in findings


def test_banned_csharp_unsafe_is_exempt_inside_a_registered_zone_and_reported_outside_one(
    tmp_path: Path,
) -> None:
    _write_zone_registry(
        tmp_path,
        "[[zones]]\n"
        'path = "bridge/WebHost"\n'
        'language = "csharp"\n'
        'purpose = "the browser host passes unmanaged function pointers to the native runtime"\n'
        'invariants = ["the unsafe code is confined to the callback registration"]\n',
    )
    source = "private static unsafe extern int Register(ulong runtime);\n"
    zone = tmp_path / "bridge" / "WebHost"
    zone.mkdir(parents=True)
    (zone / "Host.cs").write_text(source, encoding="utf-8")
    outside = tmp_path / "bridge" / "OtherHost"
    outside.mkdir(parents=True)
    (outside / "Host.cs").write_text(source, encoding="utf-8")
    findings = verify.check_banned(tmp_path)
    assert "bridge/OtherHost/Host.cs:1: unsafe block" in findings
    assert "bridge/WebHost/Host.cs:1: unsafe block" not in findings


def test_dependency_gate_allows_stdlib_only() -> None:
    assert verify.check_dependencies() == []


def test_dependency_gate_reports_third_party_python_import(tmp_path: Path) -> None:
    (tmp_path / "Cargo.toml").write_text("[workspace]\n", encoding="utf-8")
    _write_lockfile(tmp_path, [("alpha", "1.0.0")])
    _write_registry(tmp_path, [("alpha", "1.0.0", "MIT", "2026-01-01")])
    pkg = tmp_path / "tools"
    pkg.mkdir(parents=True, exist_ok=True)
    (pkg / "__init__.py").write_text("", encoding="utf-8")
    script = pkg / "sample.py"
    script.write_text(
        "import json\n"
        "import requests\n"
        "from urllib3.poolmanager import PoolManager\n"
        "from tools import helper\n",
        encoding="utf-8",
    )
    findings = verify.check_dependencies(tmp_path)
    assert findings == [
        "tools/sample.py:2: third-party import requests",
        "tools/sample.py:3: third-party import urllib3.poolmanager",
    ]


def test_dependency_gate_reports_unpaired_manifest_and_lock(tmp_path: Path) -> None:
    cargo_toml = tmp_path / "Cargo.toml"
    cargo_lock = tmp_path / "Cargo.lock"
    pkg_json = tmp_path / "package.json"
    pkg_lock = tmp_path / "package-lock.json"
    _write_registry(tmp_path, [("alpha", "1.0.0", "MIT", "2026-01-01")])
    cargo_toml.write_text("[workspace]\n", encoding="utf-8")
    assert "Cargo.toml and Cargo.lock must be committed together" in verify.check_dependencies(
        tmp_path
    )
    cargo_toml.unlink()
    _write_lockfile(tmp_path, [("alpha", "1.0.0")])
    assert verify.check_dependencies(tmp_path) == [
        "Cargo.toml and Cargo.lock must be committed together"
    ]
    cargo_toml.write_text("[workspace]\n", encoding="utf-8")
    pkg_json.write_text("{}\n", encoding="utf-8")
    assert verify.check_dependencies(tmp_path) == [
        "package.json and package-lock.json must be committed together"
    ]
    pkg_lock.write_text("{}\n", encoding="utf-8")
    assert cargo_lock.exists()
    assert verify.check_dependencies(tmp_path) == []


def _write_lockfile(root: Path, packages: list[tuple[str, str]]) -> Path:
    path = root / "Cargo.lock"
    blocks = [
        "[[package]]\n"
        f'name = "{name}"\n'
        f'version = "{version}"\n'
        'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
        for name, version in packages
    ]
    path.write_text("\n".join(blocks), encoding="utf-8")
    return path


def _write_registry(
    root: Path,
    entries: list[tuple[str, str, str | None, str]],
    section: str = "package",
) -> Path:
    path = root / "tools" / "dependency-registry.toml"
    path.parent.mkdir(parents=True, exist_ok=True)
    blocks = []
    for name, version, expression, reviewed in entries:
        block = f'[[{section}]]\nname = "{name}"\nversion = "{version}"\n'
        if expression is not None:
            block += f'license = "{expression}"\n'
        block += f'advisory_reviewed = "{reviewed}"\n'
        blocks.append(block)
    path.write_text("\n".join(blocks), encoding="utf-8")
    return path


def _write_nuget_lockfile(root: Path, packages: list[tuple[str, str]]) -> Path:
    path = root / "editor" / "Unitas.Editor" / "packages.lock.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    locked = {name: {"type": "Transitive", "resolved": version} for name, version in packages}
    path.write_text(
        json.dumps({"version": 1, "dependencies": {"net8.0": locked}}), encoding="utf-8"
    )
    return path


def test_dependency_registry_reports_unlisted_package(tmp_path: Path) -> None:
    _write_lockfile(tmp_path, [("alpha", "1.0.0")])
    _write_registry(tmp_path, [("beta", "2.0.0", "MIT", "2026-01-01")])
    findings = verify.check_dependency_registry(root=tmp_path)
    assert any("alpha 1.0.0" in finding and "no entry" in finding for finding in findings)


def test_dependency_registry_reports_disallowed_license(tmp_path: Path) -> None:
    _write_lockfile(tmp_path, [("alpha", "1.0.0")])
    _write_registry(tmp_path, [("alpha", "1.0.0", "GPL-3.0-only", "2026-01-01")])
    findings = verify.check_dependency_registry(root=tmp_path)
    assert any("GPL-3.0-only" in finding for finding in findings)
    _write_registry(tmp_path, [("alpha", "1.0.0", "MIT AND GPL-3.0-only", "2026-01-01")])
    findings = verify.check_dependency_registry(root=tmp_path)
    assert any("MIT AND GPL-3.0-only" in finding for finding in findings)
    _write_registry(
        tmp_path, [("alpha", "1.0.0", "MIT OR Apache-2.0 OR LGPL-2.1-or-later", "2026-01-01")]
    )
    assert verify.check_dependency_registry(root=tmp_path) == []


def test_dependency_registry_reports_missing_license(tmp_path: Path) -> None:
    _write_lockfile(tmp_path, [("alpha", "1.0.0")])
    _write_registry(tmp_path, [("alpha", "1.0.0", None, "2026-01-01")])
    findings = verify.check_dependency_registry(root=tmp_path)
    assert any("declares no license" in finding for finding in findings)


def test_dependency_registry_reports_unusable_advisory_date(tmp_path: Path) -> None:
    _write_lockfile(tmp_path, [("alpha", "1.0.0")])
    _write_registry(tmp_path, [("alpha", "1.0.0", "MIT", "")])
    findings = verify.check_dependency_registry(root=tmp_path)
    assert any("no advisory_reviewed date" in finding for finding in findings)
    _write_registry(tmp_path, [("alpha", "1.0.0", "MIT", "not-a-date")])
    findings = verify.check_dependency_registry(root=tmp_path)
    assert any("is not an ISO date" in finding for finding in findings)
    _write_registry(tmp_path, [("alpha", "1.0.0", "MIT", "2999-12-31")])
    findings = verify.check_dependency_registry(root=tmp_path)
    assert any("is in the future" in finding for finding in findings)


def test_dependency_registry_accepts_compliant_entries(tmp_path: Path) -> None:
    _write_lockfile(tmp_path, [("alpha", "1.0.0"), ("beta", "2.0.0")])
    _write_registry(
        tmp_path,
        [
            ("alpha", "1.0.0", "MIT OR Apache-2.0", "2026-01-01"),
            ("beta", "2.0.0", "BSD-3-Clause", "2026-01-01"),
        ],
    )
    assert verify.check_dependency_registry(root=tmp_path) == []


def test_nuget_gate_reports_unlisted_package(tmp_path: Path) -> None:
    _write_nuget_lockfile(tmp_path, [("Alpha", "1.0.0")])
    _write_registry(tmp_path, [("Beta", "2.0.0", "MIT", "2026-01-01")], "nuget")
    findings = verify.check_nuget_registry(root=tmp_path)
    assert any("Alpha 1.0.0" in finding and "no entry" in finding for finding in findings)


def test_nuget_gate_reports_disallowed_license(tmp_path: Path) -> None:
    _write_nuget_lockfile(tmp_path, [("Alpha", "1.0.0")])
    _write_registry(tmp_path, [("Alpha", "1.0.0", "GPL-3.0-only", "2026-01-01")], "nuget")
    findings = verify.check_nuget_registry(root=tmp_path)
    assert any("GPL-3.0-only" in finding for finding in findings)


def test_nuget_gate_reports_future_advisory_date(tmp_path: Path) -> None:
    _write_nuget_lockfile(tmp_path, [("Alpha", "1.0.0")])
    _write_registry(tmp_path, [("Alpha", "1.0.0", "MIT", "2999-12-31")], "nuget")
    findings = verify.check_nuget_registry(root=tmp_path)
    assert any("is in the future" in finding for finding in findings)


def test_nuget_gate_accepts_compliant_entries(tmp_path: Path) -> None:
    _write_nuget_lockfile(tmp_path, [("Alpha", "1.0.0"), ("Beta", "2.0.0")])
    _write_registry(
        tmp_path,
        [
            ("Alpha", "1.0.0", "MIT OR Apache-2.0", "2026-01-01"),
            ("Beta", "2.0.0", "BSD-3-Clause", "2026-01-01"),
        ],
        "nuget",
    )
    assert verify.check_nuget_registry(root=tmp_path) == []


def test_nuget_gate_ignores_repository_without_lockfiles(tmp_path: Path) -> None:
    assert verify.check_nuget_registry(root=tmp_path) == []
    project_dir = tmp_path / "editor" / "Unitas.Editor"
    obj_dir = project_dir / "obj"
    agent_dir = tmp_path / ".agent"
    obj_dir.mkdir(parents=True)
    agent_dir.mkdir()
    content = json.dumps(
        {"version": 1, "dependencies": {"net8.0": {"Alpha": {"resolved": "1.0.0"}}}}
    )
    (obj_dir / "packages.lock.json").write_text(content, encoding="utf-8")
    (agent_dir / "packages.lock.json").write_text(content, encoding="utf-8")
    assert verify.check_nuget_registry(root=tmp_path) == []


def test_secret_delta_reports_new_findings() -> None:
    baseline = {"a.py": [{"type": "Hex High Entropy String", "line_number": 3}]}
    scanned = {
        "a.py": [{"type": "Hex High Entropy String", "line_number": 3}],
        "b.py": [{"type": "Keyword Detector", "line_number": 7}],
    }
    assert verify.secret_delta(baseline, scanned) == [
        "secret finding not in baseline: b.py Keyword Detector"
    ]


def test_secret_scan_excludes_build_output_but_not_sources() -> None:
    build_output = (
        "target/CACHEDIR.TAG",
        "target-u2/CACHEDIR.TAG",
        "target-u3/debug/.fingerprint/crossbeam-epoch/run-build-script-build-script-build.json",
        "crates/unitas-asset/target/debug/deps/libunitas_asset.rlib",
        "checkpoint.json",
        "bin/Debug/app.dll",
        "obj/Debug/app.dll",
        "bridge/UnityEngine/bin/Release/netstandard2.1/UnityEngine.dll",
        "bridge/UnityEngine/obj/Release/netstandard2.1/project.assets.json",
        "tools/__pycache__/verify.cpython-314.pyc",
    )
    for path in build_output:
        assert any(re.search(pattern, path) for pattern in verify.SECRET_SCAN_EXCLUDES)
    sources = (
        "crates/unitas-core/src/scene_graph.rs",
        "bridge/UnityEngine/GameObject.cs",
        "tools/verify.py",
    )
    for path in sources:
        assert not any(re.search(pattern, path) for pattern in verify.SECRET_SCAN_EXCLUDES)


def test_secret_scan_excludes_agent_scratch_directories() -> None:
    scratch = (
        ".agent/tmp/development_prompt.md",
        ".opencode/state.json",
        ".omo/run-continuation/ses_deb337c08ffe2K5MiExtomhIVY.json",
    )
    for path in scratch:
        assert any(re.search(pattern, path) for pattern in verify.SECRET_SCAN_EXCLUDES)


def test_secret_scan_skips_agent_scratch_tree(tmp_path: Path) -> None:
    scratch = tmp_path / ".omo" / "run-continuation"
    scratch.mkdir(parents=True)
    (scratch / "ses_deb337c08ffe2K5MiExtomhIVY.json").write_text(
        '{"sessionID": "0Z3mQm9Qb2F0YQ=="}', encoding="utf-8"
    )
    (tmp_path / "crates").mkdir()
    (tmp_path / "crates" / "lib.rs").write_text("fn main() {}\n", encoding="utf-8")

    files = verify.secret_scan_files(tmp_path)

    assert "crates/lib.rs" in files
    assert not any(path.startswith(".omo/") for path in files)


def test_secret_scan_skips_generated_player_bundles(tmp_path: Path) -> None:
    bundle = tmp_path / "marble-rush"
    bundle.mkdir()
    (bundle / verify.PLAYER_BUNDLE_MANIFEST_FILENAME).write_text("{}\n", encoding="utf-8")
    (bundle / "MarbleRush.app").mkdir()
    (bundle / "MarbleRush.app" / "Resources").mkdir()
    (bundle / "MarbleRush.app" / "Resources" / "bundle.manifest").write_text(
        "{}\n", encoding="utf-8"
    )
    source_dir = tmp_path / "crates"
    source_dir.mkdir()
    (source_dir / "lib.rs").write_text("fn main() {}\n", encoding="utf-8")

    files = verify.secret_scan_files(tmp_path)

    assert "crates/lib.rs" in files
    assert not any(path.startswith("marble-rush/") for path in files)


def test_secret_scan_keeps_first_party_directories_that_hold_a_bundle_manifest(
    tmp_path: Path,
) -> None:
    fixture = tmp_path / "crates" / "fixture"
    fixture.mkdir(parents=True)
    (fixture / verify.PLAYER_BUNDLE_MANIFEST_FILENAME).write_text("{}\n", encoding="utf-8")
    (fixture / "scene.unity").write_text("%YAML 1.1\n", encoding="utf-8")

    files = verify.secret_scan_files(tmp_path)

    assert "crates/fixture/scene.unity" in files


def test_dotnet_format_files_skip_build_output_but_keep_sources(tmp_path: Path) -> None:
    project = tmp_path / "bridge" / "App"
    (project / "obj" / "Debug").mkdir(parents=True)
    (project / "bin" / "Release").mkdir(parents=True)
    (project / "App.csproj").write_text("<Project />\n", encoding="utf-8")
    (project / "Main.cs").write_text("class Main {}\n", encoding="utf-8")
    (project / "obj" / "Debug" / "Generated.cs").write_text("class G {}\n", encoding="utf-8")
    (project / "bin" / "Release" / "Compiled.cs").write_text("class C {}\n", encoding="utf-8")
    (tmp_path / "editor").mkdir()
    (tmp_path / ".editorconfig").write_text("root = true\n", encoding="utf-8")
    files = verify.dotnet_format_files(tmp_path)
    assert "bridge/App/Main.cs" in files
    assert "bridge/App/App.csproj" in files
    assert ".editorconfig" in files
    assert not any("obj" in name or "bin" in name for name in files)


def _fake_dotnet_run(
    calls: list[list[str]], exit_code: int = 0
) -> Callable[..., subprocess.CompletedProcess[str]]:
    def fake_run(command: list[str], **_kwargs: object) -> subprocess.CompletedProcess[str]:
        calls.append(list(command))
        if list(command)[-1] == "--version":
            return subprocess.CompletedProcess(command, 0, stdout="8.0.428\n", stderr="")
        return subprocess.CompletedProcess(command, exit_code)

    return fake_run


def test_dotnet_format_cache_hit_skips_the_formatter(tmp_path: Path) -> None:
    (tmp_path / "bridge").mkdir()
    (tmp_path / "bridge" / "Unitas.sln").write_text("sln\n", encoding="utf-8")
    cache = tmp_path / "cache.json"
    digest_calls: list[list[str]] = []
    with mock.patch.object(subprocess, "run", _fake_dotnet_run(digest_calls)):
        digest = verify.dotnet_format_digest(verify.dotnet_format_files(tmp_path), tmp_path)
    cache.write_text(json.dumps({"digest": digest}), encoding="utf-8")

    calls: list[list[str]] = []
    with mock.patch.object(subprocess, "run", _fake_dotnet_run(calls)):
        assert verify.run_dotnet_format(tmp_path, cache) == 0
    assert all(command[-1] == "--version" for command in calls)


def test_dotnet_format_runs_and_caches_on_success(tmp_path: Path) -> None:
    (tmp_path / "bridge").mkdir()
    (tmp_path / "bridge" / "Unitas.sln").write_text("sln\n", encoding="utf-8")
    cache = tmp_path / "cache.json"
    calls: list[list[str]] = []

    with mock.patch.object(subprocess, "run", _fake_dotnet_run(calls)):
        assert verify.run_dotnet_format(tmp_path, cache) == 0
    assert any(command[1:] == list(verify.DOTNET_FORMAT_COMMAND[1:]) for command in calls)
    assert json.loads(cache.read_text(encoding="utf-8"))["digest"]


def test_dotnet_format_failure_is_not_cached(tmp_path: Path) -> None:
    (tmp_path / "bridge").mkdir()
    (tmp_path / "bridge" / "Unitas.sln").write_text("sln\n", encoding="utf-8")
    cache = tmp_path / "cache.json"
    calls: list[list[str]] = []

    with mock.patch.object(subprocess, "run", _fake_dotnet_run(calls, exit_code=1)):
        assert verify.run_dotnet_format(tmp_path, cache) == 1
    assert not cache.exists()


def test_dotnet_format_digest_tracks_source_content(tmp_path: Path) -> None:
    source = tmp_path / "bridge" / "App" / "Main.cs"
    source.parent.mkdir(parents=True)
    source.write_text("class Main {}\n", encoding="utf-8")
    calls: list[list[str]] = []
    with mock.patch.object(subprocess, "run", _fake_dotnet_run(calls)):
        before = verify.dotnet_format_digest(verify.dotnet_format_files(tmp_path), tmp_path)
        source.write_text("class Main { int x; }\n", encoding="utf-8")
        after = verify.dotnet_format_digest(verify.dotnet_format_files(tmp_path), tmp_path)
    assert before != after


def _guard_table(enforcement: str) -> str:
    header = (
        "| Guard | Owner | Protected outcome | Detected condition | Claim scope | "
        "Enforcement | Retirement trigger |"
    )
    separator = "|---|---|---|---|---|---|---|"
    row = f"| G | O | p | d | c | {enforcement} | r |"
    return "## Guard inventory\n\n" + header + "\n" + separator + "\n" + row + "\n"


def test_bypass_audit_rejects_reason_comment_inside_toml_string(tmp_path: Path) -> None:
    _write_clean_pyproject(tmp_path)
    manifest = _write_clean_rust_workspace(tmp_path)
    assert verify.check_bypass(tmp_path) == []
    text = manifest.read_text(encoding="utf-8")
    manifest.write_text(
        text.replace(
            '# clean-code-policy.md bans doc comments\nmissing_errors_doc = "allow"',
            '"missing#docs" = "allow"',
        ),
        encoding="utf-8",
    )
    assert verify.check_bypass(tmp_path) == [
        "Cargo.toml:18: lint 'missing#docs' set to 'allow' lacks a reason comment"
    ]


def test_bypass_audit_flags_conditional_rust_lint_attribute(tmp_path: Path) -> None:
    _write_clean_pyproject(tmp_path)
    (tmp_path / "clean.rs").write_text(
        "pub fn add(a: i32, b: i32) -> i32 { a + b }\n", encoding="utf-8"
    )
    assert verify.check_bypass(tmp_path) == []
    nested = '#[cfg_attr(any(feature = "a", feature = "b"), allow(dead_code))]\n'
    (tmp_path / "clean.rs").write_text(
        '#[cfg_attr(feature = "extra", expect(clippy::unwrap_used))]\npub fn run() {}\n',
        encoding="utf-8",
    )
    assert verify.check_bypass(tmp_path) == [
        "clean.rs:1: rust conditional lint attribute suppression marker"
    ]
    (tmp_path / "clean.rs").write_text(f"{nested}pub fn run() {{}}\n", encoding="utf-8")
    assert verify.check_bypass(tmp_path) == [
        "clean.rs:1: rust conditional lint attribute suppression marker"
    ]
    (tmp_path / "clean.rs").write_text(
        '#[cfg_attr(feature = "extra", derive(Debug))]\npub fn run() {}\n', encoding="utf-8"
    )
    assert verify.check_bypass(tmp_path) == []


_MEASUREMENT_COUNT_WORDS = {
    "eight": 8,
    "nine": 9,
    "ten": 10,
    "eleven": 11,
    "twelve": 12,
    "thirteen": 13,
    "fourteen": 14,
    "fifteen": 15,
    "sixteen": 16,
    "seventeen": 17,
    "eighteen": 18,
    "nineteen": 19,
    "twenty": 20,
}

_EDITOR_PERF_MEASUREMENTS = (
    "editor_startup",
    "editor_project_open",
    "editor_hierarchy_search_100k",
    "editor_property_edit_undo",
    "editor_mcp_round_trip",
)


def test_verify_perf_lane_registers_the_editor_measurements() -> None:
    registered = {name for name, _ in verify_perf.MEASUREMENTS}
    for name in _EDITOR_PERF_MEASUREMENTS:
        assert name in registered
        assert name in verify_perf.EDITOR_MEASUREMENT_CEILINGS_MS
    assert set(verify_perf.EDITOR_MEASUREMENT_CEILINGS_MS) == set(_EDITOR_PERF_MEASUREMENTS)


def test_verify_perf_lane_count_matches_the_policy_fact() -> None:
    policy = (
        verify_perf.REPO_ROOT / "docs/ralph-workflow-policy/verification-policy.md"
    ).read_text(encoding="utf-8")
    for name in _EDITOR_PERF_MEASUREMENTS:
        assert f"`{name}`" in policy
    match = re.search(r"The lane reports (\w+) measurements:", policy)
    assert match is not None
    word = match.group(1)
    assert word in _MEASUREMENT_COUNT_WORDS, f"the policy states an unknown count: {word}"
    assert _MEASUREMENT_COUNT_WORDS[word] == len(verify_perf.MEASUREMENTS)


TITLE_CAPTURE_ENTRY_ID = "s8_title_checkpoint"
REPRODUCIBLE_CAPTURE_ARGUMENTS = ("--repeat", "2")


def _sample_proof_manifests() -> list[sample_manifest.SampleManifest]:
    return sample_manifest.load_manifests(verify_samples.REPO_ROOT)


def test_samples_lane_declares_the_s8_visual_scenarios_from_the_manifest() -> None:
    s8 = (
        TITLE_CAPTURE_ENTRY_ID,
        "s8_arena_countdown",
        "s8_arena2_countdown",
        "s8_arena3_countdown",
        "s8_arena_x5_checkpoint",
        "s8_results_gold_checkpoint",
    )
    marble = next(m for m in _sample_proof_manifests() if m.project == "marble-rush")
    entries = {entry.id: entry for entry in marble.entries}
    for entry_id in s8:
        assert entry_id in entries
        entry = entries[entry_id]
        assert entry.enabled
        expected_arguments = (
            REPRODUCIBLE_CAPTURE_ARGUMENTS if entry_id == TITLE_CAPTURE_ENTRY_ID else ()
        )
        assert entry.arguments == expected_arguments, (
            f"{entry_id} must run the reproducible capture twice"
            if entry_id == TITLE_CAPTURE_ENTRY_ID
            else f"{entry_id} must not pass lane arguments"
        )
        assert entry.persistence is None
        assert "scripted" in entry.front_ends
        assert "headless_editor" not in entry.front_ends
        assert (verify_samples.REPO_ROOT / "samples/marble-rush" / entry.scenario).is_file()


def test_samples_lane_lists_urp_scenarios_with_their_references() -> None:
    manifests = {manifest.project: manifest for manifest in _sample_proof_manifests()}
    urp = manifests["roll-a-ball-urp"]
    entries = {entry.id: entry for entry in urp.entries}
    open_and_inspect = entries["urp_s1_open_and_inspect"]
    quality_sweep = entries["urp_s8_quality_sweep"]
    assert open_and_inspect.enabled
    assert open_and_inspect.arguments == ("--repeat", "2")
    assert quality_sweep.enabled
    assert quality_sweep.arguments == ()
    assert tuple(Path(reference).name for reference in quality_sweep.references) == (
        "s8_quality_low.bmp",
        "s8_quality_medium.bmp",
        "s8_quality_high.bmp",
    )
    urp_dir = verify_samples.REPO_ROOT / "samples/roll-a-ball-urp"
    for entry in (open_and_inspect, quality_sweep):
        scenario_path = (urp_dir / entry.scenario).resolve()
        assert scenario_path.is_file()
        document = json.loads(scenario_path.read_text(encoding="utf-8"))
        references = [
            checkpoint["reference"]
            for checkpoint in document["checkpoints"]
            if "reference" in checkpoint
        ]
        for reference in references:
            assert (scenario_path.parent / reference).resolve().is_file()
    editor_entry = entries["editor_urp_s1_open_and_inspect"]
    assert editor_entry.enabled
    assert "headless_editor" in editor_entry.front_ends
    assert editor_entry.scenario == open_and_inspect.scenario
    assert "headless_editor" not in quality_sweep.front_ends


def test_scenario_working_directory_follows_the_scenario_scene_paths() -> None:
    urp_dir = verify_samples.REPO_ROOT / "samples/roll-a-ball-urp"
    urp_scenario = (urp_dir / "Scenarios/s8_quality_sweep.scenario.json").resolve()
    assert verify_samples.scenario_working_directory(urp_scenario, urp_dir) == urp_dir
    platformer_dir = verify_samples.REPO_ROOT / "samples/2d-platformer"
    platformer_scenario = (platformer_dir / "Scenarios/movement_smoke.json").resolve()
    assert (
        verify_samples.scenario_working_directory(platformer_scenario, platformer_dir)
        == verify_samples.REPO_ROOT
    )
    marble_dir = verify_samples.REPO_ROOT / "samples/marble-rush"
    marble_scenario = (marble_dir / "Scenarios/collect_all.json").resolve()
    assert verify_samples.scenario_working_directory(marble_scenario, marble_dir) == marble_dir


def test_scripted_records_resolve_under_their_owning_project() -> None:
    manifests = _sample_proof_manifests()
    records = verify_samples.scripted_records(manifests, verify_samples.REPO_ROOT)
    by_key = {verify_samples.record_key(record): record for record in records}
    assert len(records) == sum(
        len(sample_manifest.entries_for_front_end(manifest, "scripted")) for manifest in manifests
    )
    platformer = by_key["2d-platformer:one_way_platform"]
    assert platformer.sample_root == verify_samples.REPO_ROOT / "samples/2d-platformer"
    assert platformer.scenario_path.is_relative_to(platformer.sample_root)
    assert platformer.scenario_path.is_file()
    assert ".." not in platformer.scenario_path.parts
    marble = by_key["marble-rush:collect_all"]
    assert marble.arguments == ("--repeat", "2")
    assert marble.persistence is None


def test_persistence_environments_follow_the_manifest_groups(tmp_path: Path) -> None:
    manifests = _sample_proof_manifests()
    records = verify_samples.scripted_records(manifests, verify_samples.REPO_ROOT)
    persist_root = tmp_path / "shared"
    persist_root.mkdir()
    environments = verify_samples.scenario_environments(records, {"BASE": "1"}, persist_root)

    def env_for(project: str, entry_id: str) -> dict[str, str]:
        record = next(r for r in records if r.project == project and r.entry_id == entry_id)
        return environments[verify_samples.record_key(record)]

    assert "UNITAS_PERSISTENT_DATA_PATH" not in env_for("marble-rush", "collect_all")
    shared_write = env_for("marble-rush", "persist_write")["UNITAS_PERSISTENT_DATA_PATH"]
    shared_read = env_for("marble-rush", "persist_read")["UNITAS_PERSISTENT_DATA_PATH"]
    assert shared_write == shared_read == str(persist_root)
    ghost = env_for("marble-rush", "ghost_replay")["UNITAS_PERSISTENT_DATA_PATH"]
    assert ghost != str(persist_root)
    assert Path(ghost).is_relative_to(tmp_path)


def test_editor_steps_use_project_local_scenarios_without_relative_routing() -> None:
    manifests = _sample_proof_manifests()
    steps = verify_samples.editor_lane_steps(manifests, verify_samples.REPO_ROOT)
    assert len(steps) == sum(
        len(sample_manifest.entries_for_front_end(manifest, "headless_editor"))
        for manifest in manifests
    )
    samples_root = verify_samples.REPO_ROOT / "samples"
    for name, command, _budget, _capture, cwd in steps:
        scenario_argument = Path(command[command.index("-runScenario") + 1])
        assert scenario_argument.is_absolute()
        assert scenario_argument.is_relative_to(samples_root)
        assert ".." not in scenario_argument.parts
        project_dir = scenario_argument.relative_to(samples_root).parts[0]
        assert cwd in (verify_samples.REPO_ROOT, samples_root / project_dir)
        assert name.startswith(f"editor-scenario-{project_dir}:")


def test_lane_coverage_reports_configuration_and_unconfigured_front_ends() -> None:
    manifests = _sample_proof_manifests()
    lines = verify_samples.coverage_lines(manifests)
    text = "\n".join(lines)
    assert "coverage marble-rush scripted:" in text
    assert "coverage 2d-platformer packaged_replay: 1 enabled, 0 disabled" in text
    assert "coverage roll-a-ball-urp packaged_replay: 1 enabled, 0 disabled" in text
    assert "coverage kart-racer packaged_replay: 6 enabled, 0 disabled" in text
    assert "coverage presentation-probe packaged_replay: 2 enabled, 0 disabled" in text
    assert "coverage marble-rush packaged_replay: 1 enabled" in text
    platformer_packaged = next(
        line for line in lines if line.startswith("coverage 2d-platformer packaged_replay:")
    )
    assert "not_configured" not in platformer_packaged
    assert " enabled" in platformer_packaged
    urp_scripted = next(
        line for line in lines if line.startswith("coverage roll-a-ball-urp scripted:")
    )
    assert "disabled" in urp_scripted


def test_lane_summary_names_project_qualified_results() -> None:
    results = [("marble-rush:collect_all", 0), ("2d-platformer:movement_smoke", 3)]
    lines = verify_samples.summary_lines(results)
    assert "marble-rush:collect_all: passed" in lines
    assert "2d-platformer:movement_smoke: FAILED (exit 3)" in lines


def test_hosted_scenario_command_uses_the_native_player_project_route() -> None:
    marble = verify_samples.REPO_ROOT / "samples/marble-rush"
    command = verify_samples.hosted_scenario_command(marble)
    assert command == [
        str(verify_samples.PLAYER_BINARY),
        "--project",
        str(marble),
        "--control-stdio",
    ]
    assert "dotnet" not in command
    assert all("Unitas.Scripting" not in part for part in command)


REPEAT_COUNT = 2


def test_hosted_scenario_request_carries_the_scenario_path_and_repeat() -> None:
    scenario = verify_samples.REPO_ROOT / "samples/marble-rush/Scenarios/collect_all.json"
    assert verify_samples.scenario_repeat(("--repeat", str(REPEAT_COUNT))) == REPEAT_COUNT
    assert verify_samples.scenario_repeat(()) == 1
    assert verify_samples.hosted_scenario_request(scenario, REPEAT_COUNT) == {
        "cmd": "scenario",
        "path": str(scenario),
        "repeat": REPEAT_COUNT,
    }


def test_run_scenario_dispatches_project_local_paths(tmp_path: Path) -> None:
    marble = verify_samples.REPO_ROOT / "samples/marble-rush"
    record = verify_samples.ScenarioRecord(
        project="marble-rush",
        entry_id="collect_all",
        sample_root=marble,
        scenario_path=marble / "Scenarios/collect_all.json",
        arguments=("--repeat", "2"),
        persistence=None,
    )
    staged = tmp_path / "staged-bundle"
    staged.mkdir()
    captured: dict[str, object] = {}

    def fake_stage_project_bundle(
        project_dir: Path,
        stage_dir: Path,
        env: dict[str, str],
    ) -> Path:
        captured["project_dir"] = project_dir
        captured["stage_dir"] = stage_dir
        captured["stage_env"] = env
        return staged

    def fake_run_hosted_scenario(
        hosted_record: verify_samples.ScenarioRecord,
        env: dict[str, str],
        bundle_dir: Path,
        report_path: Path,
    ) -> int:
        captured["record"] = hosted_record
        captured["hosted_env"] = env
        captured["bundle_dir"] = bundle_dir
        captured["report_path"] = report_path
        report_path.parent.mkdir(parents=True, exist_ok=True)
        report_path.write_text('{"status": "passed"}\n', encoding="utf-8")
        return 0

    with (
        mock.patch.object(verify_samples, "stage_project_bundle", fake_stage_project_bundle),
        mock.patch.object(verify_samples, "run_hosted_scenario", fake_run_hosted_scenario),
    ):
        assert verify_samples.run_scenario(record, {"BASE": "1"}, tmp_path) == 0

    assert captured["project_dir"] == marble
    assert captured["bundle_dir"] == staged
    assert captured["hosted_env"] == {"BASE": "1"}
    assert captured["report_path"] == tmp_path / "marble-rush:collect_all_report.json"
    hosted_record = captured["record"]
    assert isinstance(hosted_record, verify_samples.ScenarioRecord)
    assert hosted_record.scenario_path == marble / "Scenarios/collect_all.json"
    assert hosted_record.arguments == ("--repeat", "2")
    request = verify_samples.scenario_control_request(record, staged)
    assert request["cmd"] == "scenario"
    assert request["path"] == str(marble / "Scenarios/collect_all.json")
    assert request["base_directory"] == str(staged)
    expected_repeat = 2
    assert request["repeat"] == expected_repeat
    command = verify_samples.scenario_control_command(staged)
    assert command == [
        str(verify_samples.PLAYER_BINARY),
        str(staged),
        "--control-stdio",
    ]


def test_run_scenario_passes_frame_rate_sweeps_to_the_hosted_player(
    tmp_path: Path,
) -> None:
    marble = verify_samples.REPO_ROOT / "samples/marble-rush"
    record = verify_samples.ScenarioRecord(
        project="marble-rush",
        entry_id="frame_independence",
        sample_root=marble,
        scenario_path=marble / "Scenarios/frame_independence.json",
        arguments=("--frame-rates", "30,60,144,240", "--repeat", "2"),
        persistence=None,
    )
    staged = tmp_path / "staged-bundle"
    staged.mkdir()
    captured: dict[str, object] = {}

    def fake_stage_project_bundle(
        _project_dir: Path,
        _stage_dir: Path,
        _env: dict[str, str],
    ) -> Path:
        return staged

    def fake_run_hosted_scenario(
        hosted_record: verify_samples.ScenarioRecord,
        _env: dict[str, str],
        _bundle_dir: Path,
        report_path: Path,
    ) -> int:
        captured["request"] = verify_samples.scenario_control_request(
            hosted_record,
            _bundle_dir,
        )
        report_path.parent.mkdir(parents=True, exist_ok=True)
        report_path.write_text(
            '{"status": "passed", "messages": [{"message": "sweep: pass"}]}\n',
            encoding="utf-8",
        )
        return 0

    with (
        mock.patch.object(verify_samples, "stage_project_bundle", fake_stage_project_bundle),
        mock.patch.object(verify_samples, "run_hosted_scenario", fake_run_hosted_scenario),
    ):
        assert verify_samples.run_scenario(record, {"BASE": "1"}, tmp_path) == 0
    assert captured["request"] == {
        "cmd": "scenario",
        "path": str(marble / "Scenarios/frame_independence.json"),
        "base_directory": str(staged),
        "repeat": 2,
        "frame_rates": [30.0, 60.0, 144.0, 240.0],
    }


def test_invalid_manifest_data_fails_before_any_process_runs(tmp_path: Path) -> None:
    scenarios = tmp_path / "samples/demo/Scenarios"
    scenarios.mkdir(parents=True)
    (scenarios / "sample-proof.json").write_text(
        '{"project": "demo", "front_ends": ["scripted"], '
        '"entries": [{"id": "demo", "scenario": "Scenarios/missing.json", "enabled": true}]}',
        encoding="utf-8",
    )
    (scenarios / "present.json").write_text("{}\n", encoding="utf-8")
    with mock.patch.object(verify_samples, "REPO_ROOT", tmp_path):
        assert verify_samples.load_lane_manifests() is None
    (scenarios / "missing.json").write_text("{}\n", encoding="utf-8")
    with mock.patch.object(verify_samples, "REPO_ROOT", tmp_path):
        manifests = verify_samples.load_lane_manifests()
    assert manifests is not None
    assert manifests[0].project == "demo"


def test_packaged_proof_uses_every_declared_contract() -> None:
    manifests = _sample_proof_manifests()
    contracts = verify_samples.packaged_contracts(manifests)
    selected = {(project, entry.id) for project, entry in contracts}
    declared = {
        (manifest.project, entry.id)
        for manifest in manifests
        for entry in manifest.entries
        if entry.enabled and entry.packaged is not None and "packaged_replay" in entry.front_ends
    }
    assert selected == declared
    assert ("marble-rush", "collect_all") in selected
    assert ("2d-platformer", "packaged_happy_path") in selected
    marble = next(entry for project, entry in contracts if project == "marble-rush")
    assert marble.id == "collect_all"
    assert marble.packaged is not None
    assert marble.packaged.assertions == (r"Pickup collected score (\d+)",)


def test_game_score_applies_the_declared_contract_assertions() -> None:
    patterns = verify_samples.compile_assertions((r"Pickup collected score (\d+)",))
    assert (
        verify_samples.game_score(["noise", "Pickup collected score 7"], patterns)
        == _SCORE_FROM_ASSERTION
    )
    assert verify_samples.game_score(["noise"], patterns) is None


_BAD_CLI_EXIT_CODE = 2


def test_verify_device_entry_point_passes_and_fails(tmp_path: Path) -> None:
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
        assert verify_device.main(["verify_device.py", "--bad"]) == _BAD_CLI_EXIT_CODE


def test_verify_perf_entry_point_passes_and_fails(tmp_path: Path) -> None:
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        assert verify_perf.main(["verify_perf.py", "--metadata"]) == 0
    assert "lane: make verify-perf" in stdout.getvalue()
    stderr = io.StringIO()
    with (
        mock.patch.object(verify_perf, "DEVICE_PLAYER_BINARY", tmp_path / "missing-player"),
        contextlib.redirect_stderr(stderr),
    ):
        assert verify_perf.main(["verify_perf.py", "--measure-player-startup"]) == 1
    assert "staged device player is missing" in stderr.getvalue()
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        assert verify_perf.main(["verify_perf.py", "--bad"]) == _BAD_CLI_EXIT_CODE


def run_fake_perf_lane(
    tmp_path: Path,
    measurement: tuple[tuple[float, float] | None, str],
) -> tuple[int, Path]:
    report_path = tmp_path / "perf-lane" / "report.json"
    with (
        mock.patch.object(verify_perf, "REPORT_PATH", report_path),
        mock.patch.object(verify_perf, "run_step", return_value=0),
        mock.patch.object(verify_perf, "stage_device_player", return_value=True),
        mock.patch.object(verify_perf, "run_measurement", return_value=measurement),
        contextlib.redirect_stdout(io.StringIO()),
    ):
        exit_code = verify_perf.main(["verify_perf.py"])
    return exit_code, report_path


def test_the_perf_lane_writes_a_report_with_a_line_for_every_measurement(tmp_path: Path) -> None:
    exit_code, report_path = run_fake_perf_lane(tmp_path, ((MEASURED_VALUE, MEASURED_CEILING), ""))
    assert exit_code == 0
    report = json.loads(report_path.read_text(encoding="utf-8"))
    assert list(report) == list(verify_perf.REPORT_FIELDS)
    assert report["lane"] == "verify-perf"
    assert report["ok"] is True
    assert report["reason"] == ""
    checks = report["checks"]
    for check in checks:
        assert list(check) == list(verify_perf.CHECK_FIELDS)
        assert check["ok"] is True
    names = [check["name"] for check in checks]
    for name, _command in verify_perf.MEASUREMENTS:
        assert name in names
    measured = {check["name"]: check for check in checks}
    assert measured["import_throughput"]["value"] == MEASURED_VALUE
    assert measured["import_throughput"]["threshold"] == MEASURED_CEILING


def test_a_failing_perf_measurement_leaves_a_report_listing_the_failing_check(
    tmp_path: Path,
) -> None:
    reason = "the test printed no parseable measurement line"
    exit_code, report_path = run_fake_perf_lane(tmp_path, (None, reason))
    assert exit_code == 1
    report = json.loads(report_path.read_text(encoding="utf-8"))
    assert report["ok"] is False
    assert report["reason"]
    failing = [check["name"] for check in report["checks"] if check["ok"] is False]
    assert failing == [name for name, _command in verify_perf.MEASUREMENTS]


def test_a_perf_lane_that_stops_at_a_build_failure_still_leaves_a_report(tmp_path: Path) -> None:
    report_path = tmp_path / "perf-lane" / "report.json"
    with (
        mock.patch.object(verify_perf, "REPORT_PATH", report_path),
        mock.patch.object(verify_perf, "run_step", return_value=1),
        contextlib.redirect_stdout(io.StringIO()),
    ):
        assert verify_perf.main(["verify_perf.py"]) == 1
    report = json.loads(report_path.read_text(encoding="utf-8"))
    assert report["ok"] is False
    assert [check["name"] for check in report["checks"]] == ["runtime-build"]
    assert report["checks"][0]["ok"] is False


def test_verify_samples_entry_point_passes_and_fails(tmp_path: Path) -> None:
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        assert verify_samples.main(["--metadata"]) == 0
    assert "lane: make verify-samples" in stdout.getvalue()
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        assert verify_samples.main(["--bad"]) == _BAD_CLI_EXIT_CODE
    assert "usage: verify_samples.py" in stdout.getvalue()
    missing_report = tmp_path / "missing_report.json"
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        assert verify_samples.check_report(missing_report) == 1
    passed_report = tmp_path / "passed_report.json"
    passed_report.write_text('{"status": "passed"}\n', encoding="utf-8")
    stdout = io.StringIO()
    with contextlib.redirect_stdout(stdout):
        assert verify_samples.check_report(passed_report) == 0


def test_size_gate_reports_file_exceeding_max_lines(tmp_path: Path) -> None:
    over_limit = verify.MAX_FILE_LINES + 1
    big_file = tmp_path / "crates" / "big.rs"
    big_file.parent.mkdir(parents=True)
    big_file.write_text("fn step() {}\n" * over_limit, encoding="utf-8")
    ok_file = tmp_path / "crates" / "ok.rs"
    ok_file.write_text("fn step() {}\n" * verify.MAX_FILE_LINES, encoding="utf-8")
    findings = verify.check_size(tmp_path)
    assert findings == [
        f"crates/big.rs:1: file exceeds {verify.MAX_FILE_LINES} lines ({over_limit} lines)"
    ]


def test_size_gate_reports_python_function_exceeding_max_lines(tmp_path: Path) -> None:
    body_lines = verify.MAX_FUNCTION_LINES
    py_file = tmp_path / "tools" / "sample.py"
    py_file.parent.mkdir(parents=True)
    body = "".join(f"    value_{index} = {index}\n" for index in range(body_lines))
    py_file.write_text(
        f"def oversize() -> int:\n{body}    return 0\n\ndef compact() -> int:\n    return 1\n",
        encoding="utf-8",
    )
    findings = verify.check_size(tmp_path)
    span = body_lines + 2
    assert findings == [
        f"tools/sample.py:1: Python function 'oversize' exceeds "
        f"{verify.MAX_FUNCTION_LINES} lines ({span} lines)"
    ]


def test_size_gate_detects_oversize_csharp_method_and_accepts_large_class(
    tmp_path: Path,
) -> None:
    cs_dir = tmp_path / "editor" / "Sample"
    cs_dir.mkdir(parents=True)
    method_body = "        step++;\n" * verify.MAX_FUNCTION_LINES
    oversize_cs = cs_dir / "Oversize.cs"
    oversize_cs.write_text(
        "namespace Sample;\n"
        "public sealed class Oversize\n"
        "{\n"
        "    public int Run()\n"
        "    {\n"
        "        var step = 0;\n"
        f"{method_body}"
        "        return step;\n"
        "    }\n"
        "}\n",
        encoding="utf-8",
    )
    half_body = "        step++;\n" * (verify.MAX_FUNCTION_LINES // 2)
    large_class_cs = cs_dir / "LargeClass.cs"
    large_class_cs.write_text(
        "namespace Sample;\n"
        "public sealed class LargeClass\n"
        "{\n"
        "    public int First()\n"
        "    {\n"
        "        var step = 0;\n"
        f"{half_body}"
        "        return step;\n"
        "    }\n"
        "    public int Second()\n"
        "    {\n"
        "        var step = 0;\n"
        f"{half_body}"
        "        return step;\n"
        "    }\n"
        "}\n",
        encoding="utf-8",
    )
    findings = verify.check_size(tmp_path)
    span = verify.MAX_FUNCTION_LINES + 4
    assert findings == [
        f"editor/Sample/Oversize.cs:5: C# method exceeds "
        f"{verify.MAX_FUNCTION_LINES} lines ({span} lines)"
    ]


def test_size_gate_skips_fixtures_and_build_bin_but_checks_src_bin(
    tmp_path: Path,
) -> None:
    over_limit = verify.MAX_FILE_LINES + 1
    oversize_source = "fn main() {}\n" * over_limit
    fixture = tmp_path / "bridge" / "Unitas.Bridge.Tests" / "Fixtures" / "Generated.cs"
    fixture.parent.mkdir(parents=True)
    fixture.write_text("// line\n" * over_limit, encoding="utf-8")
    build_bin = tmp_path / "bridge" / "App" / "bin" / "Release" / "Compiled.cs"
    build_bin.parent.mkdir(parents=True)
    build_bin.write_text("// line\n" * over_limit, encoding="utf-8")
    src_bin = tmp_path / "crates" / "unitas-build" / "src" / "bin" / "foo.rs"
    src_bin.parent.mkdir(parents=True)
    src_bin.write_text(oversize_source, encoding="utf-8")
    findings = verify.check_size(tmp_path)
    assert findings == [
        f"crates/unitas-build/src/bin/foo.rs:1: file exceeds "
        f"{verify.MAX_FILE_LINES} lines ({over_limit} lines)"
    ]


def test_javascript_banned_constructs_bypass_and_size_are_enforced(
    tmp_path: Path,
) -> None:
    tools_dir = tmp_path / "tools"
    tools_dir.mkdir(parents=True)
    script = tools_dir / "probe.mjs"
    script.write_text(
        "function ok(value) {\n  return value + 1;\n}\n",
        encoding="utf-8",
    )
    assert verify.banned_source_findings(script, root=tmp_path) == []
    assert verify.bypass_findings_in(script, root=tmp_path) == []
    assert verify.check_size(tmp_path) == []

    script.write_text(
        "// eslint-disable-next-line\n"
        "// @ts-ignore\n"
        "export function bad(x) {\n"
        "  return eval(x);\n"
        "}\n",
        encoding="utf-8",
    )
    banned = verify.banned_source_findings(script, root=tmp_path)
    assert "tools/probe.mjs:1: eslint-disable directive" in banned
    assert "tools/probe.mjs:2: typescript comment directive" in banned
    assert "tools/probe.mjs:4: eval call" in banned
    bypasses = verify.bypass_findings_in(script, root=tmp_path)
    assert "tools/probe.mjs:1: eslint-disable suppression marker" in bypasses
    assert "tools/probe.mjs:2: typescript-ignore suppression marker" in bypasses

    body = "  step += 1;\n" * verify.MAX_FUNCTION_LINES
    script.write_text(
        f"function oversize() {{\n  let step = 0;\n{body}  return step;\n}}\n",
        encoding="utf-8",
    )
    span = verify.MAX_FUNCTION_LINES + 4
    assert verify.check_size(tmp_path) == [
        f"tools/probe.mjs:1: JavaScript function exceeds "
        f"{verify.MAX_FUNCTION_LINES} lines ({span} lines)"
    ]


def _tone_capture_wav(
    tmp_path: Path,
    name: str,
    spec: tuple[float, float, float, float],
) -> Path:
    sample_rate, seconds, tone_hz, amplitude = spec
    samples = [
        int(amplitude * math.sin(2 * math.pi * tone_hz * index / sample_rate) * 32767)
        for index in range(int(sample_rate * seconds))
    ]
    path = tmp_path / name
    with wave.open(str(path), "wb") as handle:
        handle.setnchannels(1)
        handle.setsampwidth(verify_device.PCM_SAMPLE_WIDTH_BYTES)
        handle.setframerate(sample_rate)
        handle.writeframes(struct.pack(f"<{len(samples)}h", *samples))
    return path


def test_chime_capture_requires_tone_energy_at_the_logged_pickup(tmp_path: Path) -> None:
    bed = _tone_capture_wav(tmp_path, "bed.wav", (48000.0, 2.0, 220.0, 0.5))
    assert verify_device.chime_capture_reason(bed, 90)[0] is not None

    with wave.open(str(bed), "rb") as handle:
        raw = handle.readframes(handle.getnframes())
    count = len(raw) // 2
    values = list(struct.unpack(f"<{count}h", raw[: count * 2]))
    start = int((90 - 1) * 48000 / verify_device.GAME_FRAME_RATE)
    chime = _tone_capture_wav(
        tmp_path,
        "chime.wav",
        (
            float(verify_device.CHIME_TONE_SAMPLE_RATE),
            2.0,
            verify_device.CHIME_TONE_FREQUENCY_HZ,
            0.269,
        ),
    )
    with wave.open(str(chime), "rb") as handle:
        chime_raw = handle.readframes(handle.getnframes())
    chime_count = len(chime_raw) // 2
    chime_values = list(struct.unpack(f"<{chime_count}h", chime_raw[: chime_count * 2]))
    blended = list(values)
    for offset, sample in enumerate(chime_values[: int(0.25 * 8000)]):
        index = start + offset * 6
        if index < len(blended):
            blended[index] = max(-32768, min(32767, blended[index] + sample))
    mixed_path = tmp_path / "mixed.wav"
    with wave.open(str(mixed_path), "wb") as handle:
        handle.setnchannels(1)
        handle.setsampwidth(verify_device.PCM_SAMPLE_WIDTH_BYTES)
        handle.setframerate(48000)
        handle.writeframes(struct.pack(f"<{len(blended)}h", *blended))
    assert verify_device.chime_capture_reason(mixed_path, 90)[0] is None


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
    assert report["focus_delivered_count"] == 2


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
    passing = [label for label, _reason in verify_web.lane_failures(web_device_report(), packaged=True)]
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
